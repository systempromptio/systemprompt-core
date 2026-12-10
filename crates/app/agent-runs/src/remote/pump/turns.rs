//! The turns of a `Remote` session's log: the owner's prompt and each steer
//! recorded as a user message under its turn, the `RUN_FINISHED` event that
//! closes a turn the role ended (its `result` names, under `steers_untaken`,
//! the steers forwarded in the turn that the role ended it without taking, so
//! the log reads them as waiting for the next launch), and the owner's messages
//! no role ran, recorded with why under the next turn when the session ends
//! instead.
//!
//! What the owner sent beside a prompt or a steer (its `ResourceRef`s) is
//! recorded after the message as one `references_recorded` event.
//!
//! An owner message is recorded under the id its client gave it, and only
//! once: a steer whose id the log already holds is not sent to the role
//! again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use serde_json::{Map, Value};
use systemprompt_identifiers::{AgentName, ContextId, MessageId, TaskId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, RunFinishedPayload, TextMessageContentPayload, TextMessageEndPayload,
    TextMessageStartPayload,
};
use systemprompt_models::sessions::{
    ReferencesRecordedPayload, ResourceRef, SessionCustomEvent, SessionReference, TurnIndex,
};

use super::Pump;
use crate::remote::error::RemoteRunError;
use crate::sessions::SessionService;
use crate::sessions::service::custom_event;

pub(crate) const FIRST_TURN: TurnIndex = TurnIndex(1);
const STEERS_UNTAKEN: &str = "steers_untaken";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnerMessage {
    pub(crate) id: MessageId,
    pub(crate) text: String,
    pub(crate) activate: Vec<String>,
    pub(crate) agent: Option<AgentName>,
    pub(crate) resume_agent: Option<AgentName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Waiting {
    pub(crate) message: OwnerMessage,
    pub(crate) recorded: bool,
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

pub(crate) fn owner_events(
    message_id: MessageId,
    prompt: &str,
    context: &[ResourceRef],
) -> Vec<AgUiEvent> {
    let mut events = prompt_events(message_id, prompt);
    let references = SessionReference::attached_all(context);
    if references.is_empty() {
        return events;
    }
    let recorded = SessionCustomEvent::ReferencesRecorded(ReferencesRecordedPayload {
        references,
        tool_call_id: None,
    });
    match custom_event(&recorded) {
        Ok(event) => events.push(event),
        Err(error) => {
            tracing::warn!(%error, "what a message was sent with could not be recorded as references");
        },
    }
    events
}

pub(super) fn turn_finished(
    context_id: &ContextId,
    turn: TurnIndex,
    untaken: &[MessageId],
) -> AgUiEvent {
    let result = (!untaken.is_empty()).then(|| {
        let ids = untaken
            .iter()
            .map(|id| Value::String(id.as_str().to_owned()))
            .collect();
        let mut result = Map::new();
        result.insert(STEERS_UNTAKEN.to_owned(), Value::Array(ids));
        Value::Object(result)
    });
    AgUiEvent::RunFinished {
        timestamp: Utc::now(),
        payload: RunFinishedPayload {
            thread_id: context_id.clone(),
            run_id: TaskId::new(format!("{context_id}-turn-{}", turn.0)),
            result,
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
                owner_events(message.id.clone(), &message.text, context),
            )
            .await?;
        if recorded.is_empty() {
            return Ok(false);
        }
        self.forwarded.push((message.clone(), context.to_vec()));
        Ok(true)
    }
}
