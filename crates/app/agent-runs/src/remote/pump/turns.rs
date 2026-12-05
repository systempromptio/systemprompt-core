//! The turns of a `Remote` session's log: the owner's prompt and each steer
//! recorded as a user message under its turn, the `RUN_FINISHED` event that
//! closes a turn the role ended, and the owner's messages no role ran,
//! recorded with why under the next turn when the session ends instead.
//!
//! An owner message is recorded under the id its client gave it, and only
//! once: a steer whose id the log already holds is not sent to the role
//! again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_identifiers::{ContextId, MessageId, TaskId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, RunFinishedPayload, TextMessageContentPayload, TextMessageEndPayload,
    TextMessageStartPayload,
};
use systemprompt_models::sessions::{ResourceRef, TurnIndex};

use super::Pump;
use crate::remote::error::RemoteRunError;
use crate::sessions::SessionService;

pub(crate) const FIRST_TURN: TurnIndex = TurnIndex(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnerMessage {
    pub(crate) id: MessageId,
    pub(crate) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) message: OwnerMessage,
    pub(crate) recorded: bool,
}

pub(crate) fn opening_prompt_id(context_id: &ContextId) -> MessageId {
    MessageId::new(format!("{context_id}-prompt-{}-0", FIRST_TURN.0))
}

pub(crate) fn prompt_events(message_id: MessageId, prompt: &str) -> Vec<AgUiEvent> {
    let now = Utc::now();
    vec![
        AgUiEvent::TextMessageStart {
            timestamp: now,
            payload: TextMessageStartPayload {
                message_id: message_id.clone(),
                role: MessageRole::User,
            },
        },
        AgUiEvent::TextMessageContent {
            timestamp: now,
            payload: TextMessageContentPayload {
                message_id: message_id.clone(),
                delta: prompt.to_owned(),
            },
        },
        AgUiEvent::TextMessageEnd {
            timestamp: now,
            payload: TextMessageEndPayload { message_id },
        },
    ]
}

pub(super) fn turn_finished(context_id: &ContextId, turn: TurnIndex) -> AgUiEvent {
    AgUiEvent::RunFinished {
        timestamp: Utc::now(),
        payload: RunFinishedPayload {
            thread_id: context_id.clone(),
            run_id: TaskId::new(format!("{context_id}-turn-{}", turn.0)),
            result: None,
        },
    }
}

pub(crate) async fn record_unrun(
    sessions: &SessionService,
    context_id: &ContextId,
    messages: &[OwnerMessage],
    why: Option<AgUiEvent>,
) {
    if messages.is_empty() && why.is_none() {
        return;
    }
    let recorded = async {
        let turn = sessions.next_turn(context_id).await?;
        let mut events = Vec::new();
        for message in messages {
            events.extend(prompt_events(message.id.clone(), &message.text));
        }
        events.extend(why);
        sessions
            .append_next(context_id, turn, events)
            .await
            .map(drop)
    }
    .await;
    if let Err(error) = recorded {
        tracing::warn!(%context_id, %error, "messages no role ran, or why the session ended, were not recorded");
    }
}

impl Pump {
    pub(super) async fn record_steer(
        &mut self,
        message: &OwnerMessage,
        context: &[ResourceRef],
    ) -> Result<bool, RemoteRunError> {
        let recorded = self
            .sessions
            .append_next(
                &self.context_id,
                self.turn,
                prompt_events(message.id.clone(), &message.text),
            )
            .await?;
        if recorded.is_empty() {
            return Ok(false);
        }
        self.forwarded.push((message.clone(), context.to_vec()));
        Ok(true)
    }
}
