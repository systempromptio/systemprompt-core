//! The turns of a `Remote` session's log: the owner's prompt and each steer
//! recorded as a user message under its turn, the `RUN_FINISHED` event that
//! closes a turn the role ended, and the owner's messages no role ran,
//! recorded with why under the next turn when the session ends instead.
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

pub(crate) async fn record_unrun(
    sessions: &SessionService,
    context_id: &ContextId,
    texts: &[String],
    why: Option<AgUiEvent>,
) {
    if texts.is_empty() && why.is_none() {
        return;
    }
    let recorded = async {
        let turn = sessions.next_turn(context_id).await?;
        let mut events = Vec::new();
        for (nth, text) in (1_u32..).zip(texts) {
            events.extend(prompt_events(context_id, turn, nth, text));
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
        text: &str,
        context: &[ResourceRef],
    ) -> Result<(), RemoteRunError> {
        self.forwarded.push((text.to_owned(), context.to_vec()));
        let nth = u32::try_from(self.forwarded.len()).unwrap_or(u32::MAX);
        self.sessions
            .append_next(
                &self.context_id,
                self.turn,
                prompt_events(&self.context_id, self.turn, nth, text),
            )
            .await?;
        Ok(())
    }
}
