//! Carrying out a control command against the running engine, and waiting
//! on the feed while the session is idle.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Write;

use systemprompt_engine::run::{Engine, PromptInput, Reply, RunStatus};
use systemprompt_engine::store::{MessageId, SessionId};
use systemprompt_identifiers::AgentName;
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_models::session::run::Delivery;
use systemprompt_models::session::{Message, MessageWithParts};
use systemprompt_models::sessions::DeskDecision;
use systemprompt_routines::model::{ChatAnswer, ChatRequestId};

use super::{ControlCommand, ControlError, ControlFeed, Idle};
use crate::command::event::RunEvent;
use crate::command::exit::ExitStatus;
use crate::command::permission::AnswerSource;
use crate::command::pump::{Limits, Pump, PumpError, desk_next, expired};

const DECLINED: &str = "the person declined";

fn nth_prompt(messages: &[MessageWithParts], prompt: usize) -> Option<MessageId> {
    let index = prompt.checked_sub(1)?;
    messages
        .iter()
        .filter_map(|entry| match &entry.message {
            Message::User(user) if !user.system => Some(user.id.clone()),
            Message::User(_) | Message::Assistant(_) => None,
        })
        .nth(index)
}

pub(crate) async fn next(controls: &mut Option<ControlFeed>) -> Result<ControlCommand, PumpError> {
    match controls {
        Some(feed) => feed
            .recv()
            .await
            .unwrap_or(Ok(ControlCommand::End {}))
            .map_err(PumpError::Control),
        None => std::future::pending().await,
    }
}

async fn send(
    engine: &Engine,
    template: &PromptInput,
    (text, activate, agent): (String, Vec<String>, Option<AgentName>),
    delivery: Delivery,
) -> Result<(), PumpError> {
    let input = PromptInput {
        text,
        delivery,
        activate: [template.activate.clone(), activate].concat(),
        agent: steered_agent(template, agent),
        ..template.clone()
    };
    let admitted = engine.prompt(input).await;
    admitted.map(|_| ()).map_err(PumpError::Engine)
}

#[must_use]
pub fn steered_agent(template: &PromptInput, agent: Option<AgentName>) -> Option<String> {
    agent.map_or_else(
        || template.agent.clone(),
        |agent| Some(agent.as_str().to_owned()),
    )
}

async fn revert(engine: &Engine, root: &SessionId, prompt: usize) -> Result<(), PumpError> {
    let messages = engine.messages(root).await;
    let messages = messages.map_err(PumpError::Engine)?;
    let message_id = nth_prompt(&messages, prompt)
        .ok_or(PumpError::Control(ControlError::NoSuchPrompt { prompt }))?;
    let reverted = engine.revert(root, &message_id).await;
    reverted.map(|_| ()).map_err(PumpError::Engine)
}

impl<W: Write + Send> Pump<'_, W> {
    pub(crate) async fn carry_out(&mut self, command: ControlCommand) -> Result<(), PumpError> {
        match command {
            ControlCommand::Prompt { text } => {
                self.steers_taken = self.steers_taken.saturating_add(1);
                send(
                    self.engine,
                    &self.template,
                    (text, Vec::new(), None),
                    Delivery::Queue,
                )
                .await
            },
            ControlCommand::Steer {
                text,
                activate,
                agent,
            } => {
                self.steers_taken = self.steers_taken.saturating_add(1);
                send(
                    self.engine,
                    &self.template,
                    (text, activate, agent),
                    Delivery::Steer,
                )
                .await
            },
            ControlCommand::Abort {} => {
                self.interrupt(ExitStatus::Aborted);
                Ok(())
            },
            ControlCommand::Revert { prompt } => revert(self.engine, &self.root, prompt).await,
            ControlCommand::Reply {
                id,
                reply,
                input_hash,
            } => self.reply(&id, reply, input_hash.as_deref()),
            ControlCommand::Answer { id, answers } => self.answer_question(&id, answers),
            ControlCommand::Desk { id, decision, text } => {
                self.answer_desk(&id, decision, text);
                Ok(())
            },
            ControlCommand::End {} => self.close(),
        }
    }

    fn answer_question(
        &mut self,
        id: &QuestionId,
        answers: Vec<Vec<String>>,
    ) -> Result<(), PumpError> {
        let held = self
            .waiting
            .as_mut()
            .and_then(|waiting| waiting.release_question(id));
        let Some(session_id) = held else {
            tracing::warn!(question = %id, "no question request waits under that id");
            return Ok(());
        };
        let answers = (!answers.is_empty()).then_some(answers);
        if !self.engine.answer_question(id, answers.clone()) {
            tracing::warn!(question = %id, "the answer was not applied");
            return Ok(());
        }
        self.emit(&RunEvent::QuestionAnswered {
            id: id.clone(),
            session_id,
            answers,
            source: AnswerSource::Control,
        })
    }

    fn answer_desk(&self, id: &str, decision: DeskDecision, text: String) {
        let Some((desk, _)) = self.feeds.desk.as_ref() else {
            tracing::warn!(request = id, "this run has no desk");
            return;
        };
        let Ok(id) = ChatRequestId::try_new(id) else {
            tracing::warn!("a desk answer names no request");
            return;
        };
        let answer = match decision {
            DeskDecision::Accept => ChatAnswer {
                id,
                text,
                error: false,
            },
            DeskDecision::Reject => ChatAnswer {
                id,
                text,
                error: true,
            },
            DeskDecision::Decline => ChatAnswer {
                id,
                text: if text.is_empty() {
                    DECLINED.to_owned()
                } else {
                    text
                },
                error: true,
            },
        };
        if !desk.answer(answer).accepted {
            tracing::warn!("no desk request waits under that id");
        }
    }

    pub(crate) async fn while_idle(&mut self, limits: &Limits<'_>) -> Result<Idle, PumpError> {
        loop {
            if self.engine.status(&self.root) != RunStatus::Idle {
                return Ok(Idle::Running);
            }
            if self.feeds.controls.is_none() {
                return Ok(Idle::Closed);
            }
            tokio::select! {
                biased;
                change = self.feeds.changes.recv() => self.on_change(change)?,
                event = self.feeds.events.recv() => {
                    self.on_event(event)?;
                    self.report_due_connections().await?;
                },
                command = next(&mut self.feeds.controls) => match command? {
                    ControlCommand::End {} => self.close()?,
                    command => return Ok(Idle::Command(command)),
                },
                desk = desk_next(&mut self.feeds.desk) => self.on_desk(desk)?,
                () = limits.cancel.cancelled() => {
                    self.interrupted = Some(ExitStatus::Aborted);
                    return Ok(Idle::Closed);
                },
                () = expired(limits.deadline) => {
                    self.interrupted = Some(ExitStatus::TimedOut);
                    return Ok(Idle::Closed);
                },
            }
        }
    }

    fn reply(
        &mut self,
        id: &PermissionId,
        reply: Reply,
        input_hash: Option<&str>,
    ) -> Result<(), PumpError> {
        let held = self
            .waiting
            .as_mut()
            .and_then(|waiting| waiting.release(id));
        let Some(session_id) = held else {
            tracing::warn!(permission = %id, "no permission request waits under that id");
            return Ok(());
        };
        let replied = match input_hash {
            Some(hash) => self.engine.reply_bound_permission(id, reply.clone(), hash),
            None => self.engine.reply_permission(id, reply.clone()),
        };
        if !replied {
            let held = input_hash.is_some()
                && self
                    .waiting
                    .as_mut()
                    .is_some_and(|waiting| waiting.hold(id, &session_id));
            tracing::warn!(permission = %id, held, "the reply was not applied");
            return Ok(());
        }
        self.emit(&RunEvent::PermissionReplied {
            id: id.clone(),
            session_id,
            reply,
            source: AnswerSource::Control,
        })
    }

    fn close(&mut self) -> Result<(), PumpError> {
        self.feeds.controls = None;
        self.drain()?;
        let Some(mut waiting) = self.waiting.take() else {
            return Ok(());
        };
        let questions = waiting.drain_questions();
        for (id, session_id) in waiting.drain() {
            self.answer(&id, &session_id)?;
        }
        for (id, session_id) in questions {
            self.settle_question(&id, &session_id)?;
        }
        Ok(())
    }
}
