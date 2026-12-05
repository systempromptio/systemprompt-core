//! A `Remote` run's transcript as run events: the session's messages
//! snapshot, which the run reader receives with the session detail, read
//! back as one `TEXT_MESSAGE_CONTENT` per message with text and one
//! `TOOL_CALL_START` per tool call, so a run whose live stream showed
//! nothing to read still shows what its role said and ran.
//!
//! A message or tool call the live stream already told (by message id or
//! tool call id) is left out, so a run of several turns shows each message
//! once whichever turn's stream carried it. The read-back events sit at the
//! snapshot's cursor in the turn of the last `RUN_FINISHED` the reader has
//! seen; the followed stream reads every turn until the session is finished
//! or released, so that is the session's last turn. The run reader reads the
//! transcript back only once its live stream was read to its end, so the
//! live events stay whole and in order before it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde_json::Value;
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::{AgUiEvent, TextMessageContentPayload, ToolCallStartPayload};
use systemprompt_models::sessions::{
    ArgumentRedaction, ClientEvent, ClientSessionEvent, SessionCursor, SessionEvent, TurnIndex,
};

use crate::client::core::ObservedEvent;

const TOOL_ROLE: &str = "tool";

struct AlreadyServed;

impl ArgumentRedaction for AlreadyServed {
    fn redact_arguments(&self, raw: &str) -> String {
        raw.to_owned()
    }

    // JSON: the served snapshot's message, already redacted by the instance.
    fn redact_message(&self, raw: &Value) -> Value {
        raw.clone()
    }
}

#[derive(Debug, Default)]
pub(super) struct Told {
    messages: HashSet<String>,
    calls: HashSet<String>,
}

impl Told {
    pub(super) fn of(events: &[ObservedEvent]) -> Self {
        let mut told = Self::default();
        for event in events {
            match event.agui() {
                AgUiEvent::TextMessageContent { payload, .. } => {
                    told.messages.insert(payload.message_id.as_str().to_owned());
                },
                AgUiEvent::ToolCallStart { payload, .. } => {
                    told.calls.insert(payload.tool_call_id.as_str().to_owned());
                },
                _ => {},
            }
        }
        told
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Placement {
    pub(super) seq: SessionCursor,
    pub(super) turn: TurnIndex,
}

pub(super) fn transcript_events(
    messages: &ClientEvent,
    told: &Told,
    at: Placement,
) -> Vec<ObservedEvent> {
    let AgUiEvent::MessagesSnapshot { timestamp, payload } = messages.as_agui() else {
        return Vec::new();
    };
    payload
        .messages
        .iter()
        .flat_map(|message| message_events(*timestamp, message, told))
        .map(|event| {
            let raw = SessionEvent {
                seq: at.seq,
                turn: at.turn,
                event,
            };
            ObservedEvent::from(ClientSessionEvent::project(raw, &AlreadyServed))
        })
        .collect()
}

// JSON: one AG-UI message of the snapshot, free-form by the protocol.
fn message_events(timestamp: DateTime<Utc>, message: &Value, told: &Told) -> Vec<AgUiEvent> {
    let id = message
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let role = message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut events = Vec::new();
    if role != TOOL_ROLE
        && !told.messages.contains(id)
        && let Some(text) = message.get("content").and_then(Value::as_str)
        && !text.is_empty()
    {
        events.push(AgUiEvent::TextMessageContent {
            timestamp,
            payload: TextMessageContentPayload {
                message_id: MessageId::new(id),
                delta: text.to_owned(),
            },
        });
    }
    let calls = message.get("toolCalls").and_then(Value::as_array);
    for call in calls.into_iter().flatten() {
        let call_id = call.get("id").and_then(Value::as_str).unwrap_or_default();
        if told.calls.contains(call_id) {
            continue;
        }
        let name = call
            .get("function")
            .and_then(|function| function.get("name"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        events.push(AgUiEvent::ToolCallStart {
            timestamp,
            payload: ToolCallStartPayload {
                tool_call_id: AiToolCallId::new(call_id),
                tool_call_name: name.to_owned(),
                parent_message_id: Some(MessageId::new(id)),
            },
        });
    }
    events
}
