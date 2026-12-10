//! A [`ControlCommand`] from the instance carried out on the host's engine.
//!
//! A steer reaches the running turn at its next step and a prompt queues
//! behind it, in the session's directory with its agent (a steer that names
//! an agent runs as that one, and a target that began as the engine's `plan`
//! agent names none for a steer that names none, so an accepted plan is not
//! planned again); an abort stops the
//! run; a reply answers the held permission bound to its input hash, and an
//! allow that names none is dropped, as the Remote role's bound control
//! reader drops it (a reject needs no hash). `revert` and `end` belong to a
//! headless run's own control stream and are never built from a device
//! control, so they are refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use systemprompt_engine::run::{Engine, PromptInput};
use systemprompt_engine::store::SessionId;
use systemprompt_models::session::run::Delivery;

use crate::command::{ControlCommand, Steered, steered_name};

#[derive(Debug, Clone)]
pub(super) struct Target {
    pub(super) session: SessionId,
    pub(super) directory: PathBuf,
    pub(super) agent: String,
}

pub(super) async fn apply(engine: &Engine, target: &Target, command: ControlCommand) -> bool {
    if command.is_unbound_allow() {
        tracing::warn!(session = %target.session, "an allow names no input hash; refused");
        return false;
    }
    match command {
        ControlCommand::Prompt { text } => {
            prompt(engine, target, Steered::plain(text), Delivery::Queue).await
        },
        ControlCommand::Steer {
            text,
            activate,
            agent,
            resume_agent,
        } => {
            let steered = Steered {
                text,
                activate,
                agent,
                resume_agent,
            };
            prompt(engine, target, steered, Delivery::Steer).await
        },
        ControlCommand::Abort {} => engine.abort(&target.session),
        ControlCommand::Reply {
            id,
            reply,
            input_hash,
        } => match input_hash {
            Some(hash) => engine.reply_bound_permission(&id, reply, &hash),
            None => engine.reply_permission(&id, reply),
        },
        ControlCommand::Answer { id, answers } => {
            engine.answer_question(&id, (!answers.is_empty()).then_some(answers))
        },
        ControlCommand::Desk { .. } => {
            tracing::warn!(session = %target.session, "a device session answers its desk in its own window");
            false
        },
        ControlCommand::Revert { .. } | ControlCommand::End {} => {
            tracing::warn!(session = %target.session, "a device control cannot revert or end a session");
            false
        },
    }
}

async fn prompt(engine: &Engine, target: &Target, steered: Steered, delivery: Delivery) -> bool {
    let input = PromptInput {
        session_id: target.session.clone(),
        directory: target.directory.clone(),
        text: steered.text,
        attachments: Vec::new(),
        agent: steered_name(Some(&target.agent), steered.agent),
        resume_agent: steered.resume_agent.map(|agent| agent.as_str().to_owned()),
        model: None,
        delivery,
        form: None,
        effort: None,
        approval: None,
        activate: steered.activate,
    };
    match engine.prompt(input).await {
        Ok(_admitted) => true,
        Err(error) => {
            tracing::warn!(session = %target.session, %error, "the steer was not admitted");
            false
        },
    }
}
