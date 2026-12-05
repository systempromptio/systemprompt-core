//! The turns of a `Remote` session's log: the owner's prompt and each steer
//! recorded as a user message under its turn, and the `RUN_FINISHED` event
//! that closes a turn the role ended.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_identifiers::{ContextId, MessageId, TaskId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, RunFinishedPayload, TextMessageContentPayload, TextMessageEndPayload,
    TextMessageStartPayload,
};
use systemprompt_models::sessions::TurnIndex;

use super::Pump;
use crate::remote::error::RemoteRunError;

pub(crate) const FIRST_TURN: TurnIndex = TurnIndex(1);

pub(crate) fn prompt_events(
    context_id: &ContextId,
    turn: TurnIndex,
    nth: u32,
    prompt: &str,
) -> Vec<AgUiEvent> {
    let message_id = MessageId::new(format!("{context_id}-prompt-{}-{nth}", turn.0));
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

impl Pump {
    pub(super) async fn record_steer(&mut self, text: &str) -> Result<(), RemoteRunError> {
        self.steers = self.steers.saturating_add(1);
        self.sessions
            .append_next(
                &self.context_id,
                self.turn,
                prompt_events(&self.context_id, self.turn, self.steers, text),
            )
            .await?;
        Ok(())
    }
}
