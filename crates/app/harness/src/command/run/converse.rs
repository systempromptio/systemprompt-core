//! The conversation of one headless run: its prompts in turn, then the
//! control feed's commands while the session is idle, each turn followed
//! until the session is idle again and its outcome read. A one-turn run
//! writes `turn_ended` and returns once a turn leaves nothing waiting; the
//! line counts every steer and prompt taken from the control feed, and the
//! run reads nothing from the feed after it. On the session projection a
//! session this run opened is restated as a baseline after `started`; a
//! resumed one is not, since its record already holds it and a role is
//! launched again for every turn, unless it was rebuilt from more changes
//! than the role restates after (`remote::RESTATE_AFTER`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Write;

use systemprompt_engine::run::{Admitted, PromptInput};
use systemprompt_models::session::Session;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::sessions::RemoteRoleLine;
use tokio::time::Instant;

use super::Parts;
use crate::command::control::{ControlCommand, Idle};
use crate::command::event::{EventWriter, RunEvent};
use crate::command::exit::ExitStatus;
use crate::command::permission::{Decider, WaitingAsks};
use crate::command::pump::{Feeds, Limits, Pump, PumpError};
use crate::command::stop::Stop;
use crate::command::{Steered, engine_record};

pub(super) async fn converse<W: Write + Send>(
    parts: &Parts<'_>,
    feeds: Feeds,
    session: &Session,
    decider: &mut Decider,
    out: &mut EventWriter<W>,
) -> Result<(), Stop> {
    let request = parts.request;
    let limits = Limits {
        cancel: parts.cancel,
        deadline: request.timeout.map(|limit| Instant::now() + limit),
    };
    let mut pump = Pump {
        engine: &parts.composition.engine,
        root: session.id.clone(),
        decider,
        waiting: parts.asks_wait.then(WaitingAsks::default),
        out,
        feeds,
        template: PromptInput {
            session_id: session.id.clone(),
            directory: session.directory.clone(),
            text: String::new(),
            attachments: Vec::new(),
            agent: request.agent.clone(),
            resume_agent: request.resume_agent.clone(),
            model: request.model.clone(),
            delivery: Delivery::Queue,
            form: None,
            effort: request.effort.clone(),
            approval: request.approval,
            activate: request.activate.clone(),
        },
        failure: None,
        interrupted: None,
        titled: !session.title.is_empty(),
        steers_taken: 0,
        connections_due: false,
    };
    pump.emit(&RunEvent::Started {
        session_id: session.id.clone(),
        directory: session.directory.clone(),
        permission_mode: request.permission_mode,
        product: parts.host.info.product.to_owned(),
        version: parts.host.info.version.to_owned(),
    })
    .map_err(Stop::of_pump)?;
    if request.resume.is_none() || parts.opening.restates() {
        engine_record::write_baseline(pump.out, pump.engine.store(), &pump.root)
            .map_err(|error| Stop::of_pump(PumpError::Output(error)))?;
    }
    pump.report_connections().await.map_err(Stop::of_pump)?;
    pump.desk_pending().map_err(Stop::of_pump)?;
    for (index, text) in request.prompts.iter().enumerate() {
        turn(&mut pump, Steered::plain(text.clone()), index == 0, &limits).await?;
    }
    while_open(&mut pump, &limits, request.release_on_idle).await
}

async fn while_open<W: Write + Send>(
    pump: &mut Pump<'_, W>,
    limits: &Limits<'_>,
    release: bool,
) -> Result<(), Stop> {
    if ended(pump, release)? {
        return Ok(());
    }
    loop {
        match pump.while_idle(limits).await.map_err(Stop::of_pump)? {
            Idle::Closed => break,
            Idle::Running => follow(pump, false, limits).await?,
            Idle::Command(ControlCommand::Prompt { text }) => {
                pump.steers_taken = pump.steers_taken.saturating_add(1);
                turn(pump, Steered::plain(text), false, limits).await?;
            },
            Idle::Command(ControlCommand::Steer {
                text,
                activate,
                agent,
                resume_agent,
            }) => {
                pump.steers_taken = pump.steers_taken.saturating_add(1);
                let steered = Steered {
                    text,
                    activate,
                    agent,
                    resume_agent,
                };
                turn(pump, steered, false, limits).await?;
            },
            Idle::Command(command) => pump.carry_out(command).await.map_err(Stop::of_pump)?,
        }
        if pump.interrupted.is_some() {
            break;
        }
        if ended(pump, release)? {
            return Ok(());
        }
    }
    pump.interrupted.map_or(Ok(()), |status| {
        Err(Stop {
            status,
            message: None,
        })
    })
}

fn ended<W: Write + Send>(pump: &mut Pump<'_, W>, release: bool) -> Result<bool, Stop> {
    if !release || !pump.turn_end().releases() {
        return Ok(false);
    }
    let line = RemoteRoleLine::TurnEnded {
        session: pump.root.clone(),
        steers: pump.steers_taken,
    };
    pump.out
        .emit_line(&line)
        .map_err(|error| Stop::of_pump(PumpError::Output(error)))?;
    Ok(true)
}

async fn turn<W: Write + Send>(
    pump: &mut Pump<'_, W>,
    steered: Steered,
    first: bool,
    limits: &Limits<'_>,
) -> Result<(), Stop> {
    let engine = pump.engine;
    pump.failure = None;
    let mut input = steered.into_input(&pump.template, Delivery::Queue);
    if first {
        input.agent.clone_from(&pump.template.agent);
    }
    let admitted = engine
        .prompt(input)
        .await
        .map_err(|error| Stop::of_engine(&error))?;
    if !matches!(admitted, Admitted::Started { .. }) {
        return Err(Stop::new(
            ExitStatus::Internal,
            "the session was busy when a prompt was admitted",
        ));
    }
    follow(pump, first, limits).await
}

async fn follow<W: Write + Send>(
    pump: &mut Pump<'_, W>,
    first: bool,
    limits: &Limits<'_>,
) -> Result<(), Stop> {
    let engine = pump.engine;
    let pumped = async {
        pump.until_idle(limits).await?;
        if first {
            pump.settle_title().await?;
        }
        Ok::<(), PumpError>(())
    }
    .await;
    if let Err(error) = pumped {
        engine.abort(&pump.root);
        return Err(Stop::of_pump(error));
    }
    let messages = engine.messages(&pump.root).await;
    let (status, message) = pump.outcome(messages);
    if status.is_success() {
        Ok(())
    } else {
        Err(Stop { status, message })
    }
}
