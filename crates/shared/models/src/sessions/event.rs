//! The session log: ordered AG-UI events with a sequence number, and the
//! typed custom events a session adds to the AG-UI vocabulary.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::SessionEventName;
use crate::agui::{AgUiEvent, CustomPayload, GenericCustomPayload, JsonPatchOperation};

/// A position in one session's log.
///
/// Numbers start at 0, rise by one per
/// event and are never reused, so a client that has seen `n` resumes from
/// `n + 1` and sees no gap and no duplicate. Sent as the SSE event id and
/// read back from `Last-Event-ID`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
pub struct SessionCursor(pub u64);

impl SessionCursor {
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

/// Which turn of a session an event belongs to. The log is one ordered
/// sequence per turn; turns are numbered from 0.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(transparent)]
pub struct TurnIndex(pub u32);

/// One entry of a session's log: an AG-UI event at its position.
///
/// The event set is the AG-UI vocabulary core already defines (run and step
/// lifecycle, text, reasoning, tool calls, state snapshot and delta,
/// custom); what a session adds travels as a `CUSTOM` event whose name is a
/// [`super::SessionEventName`] and whose value is the matching
/// [`super::SessionCustomEvent`] body.
///
/// This is the raw entry, device and instance internal: a device publishes
/// it ([`super::PublishBatch`]) and the instance stores it, tool-call
/// arguments verbatim. It is never served to a client: the client stream,
/// [`crate::ApiPaths::SESSION_STREAM_ROUTE`], serves [`ClientSessionEvent`],
/// which only [`ClientSessionEvent::project`] builds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEvent {
    pub seq: SessionCursor,
    pub turn: TurnIndex,
    pub event: AgUiEvent,
}

/// The redaction the server applies before a session event reaches a
/// client: the audit views' rules (`systemprompt_logging::sanitize`), the
/// same ones [`super::ApprovalView::summary`] is written by.
///
/// The instance
/// implements it; this crate only names what is redacted.
pub trait ArgumentRedaction {
    fn redact_arguments(&self, raw: &str) -> String;

    // JSON: AG-UI message snapshots are free-form and carry tool-call
    // arguments inside them.
    fn redact_message(&self, raw: &Value) -> Value;

    // JSON: tool results, state and custom values are free-form AG-UI fields;
    // each is redacted as its JSON text, the way an argument delta is.
    fn redact_value(&self, raw: &Value) -> Value {
        let redacted = self.redact_arguments(&raw.to_string());
        serde_json::from_str(&redacted).unwrap_or(Value::String(redacted))
    }
}

/// An AG-UI event as a client may see it, every free-form field redacted.
///
/// Tool-call arguments, in a `TOOL_CALL_ARGS` delta or inside a
/// `MESSAGES_SNAPSHOT`, are replaced by their redaction, and so are tool
/// results, state snapshots and deltas and custom event values. An
/// `engine_changed` event keeps its position with its body withheld: its
/// value is `{}`.
///
/// The field is private, so the only way to hold one is
/// [`ClientSessionEvent::project`] over a raw [`SessionEvent`].
///
/// A client deserialises one only from what the instance served, which is
/// already the redacted projection; deserialising redacts nothing, and the
/// instance never builds one from the wire.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClientEvent(AgUiEvent);

impl ClientEvent {
    #[must_use]
    pub const fn as_agui(&self) -> &AgUiEvent {
        &self.0
    }
}

/// One entry of a session's log as `SESSION_STREAM_ROUTE` serves it: the
/// position of the raw entry and its redacted event.
///
/// A distinct type from
/// [`SessionEvent`], so a handler cannot serve the raw log by accident.
///
/// A client deserialises it only from the stream, the already-redacted
/// projection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientSessionEvent {
    pub seq: SessionCursor,
    pub turn: TurnIndex,
    pub event: ClientEvent,
}

impl ClientSessionEvent {
    #[must_use]
    pub fn project(raw: SessionEvent, redaction: &impl ArgumentRedaction) -> Self {
        let event = match raw.event {
            AgUiEvent::ToolCallArgs {
                timestamp,
                mut payload,
            } => {
                payload.delta = redaction.redact_arguments(&payload.delta);
                AgUiEvent::ToolCallArgs { timestamp, payload }
            },
            AgUiEvent::MessagesSnapshot {
                timestamp,
                mut payload,
            } => {
                payload.messages = payload
                    .messages
                    .iter()
                    .map(|message| redaction.redact_message(message))
                    .collect();
                AgUiEvent::MessagesSnapshot { timestamp, payload }
            },
            AgUiEvent::ToolCallResult {
                timestamp,
                mut payload,
            } => {
                payload.content = redaction.redact_value(&payload.content);
                AgUiEvent::ToolCallResult { timestamp, payload }
            },
            AgUiEvent::StateSnapshot {
                timestamp,
                mut payload,
            } => {
                payload.snapshot = redaction.redact_value(&payload.snapshot);
                AgUiEvent::StateSnapshot { timestamp, payload }
            },
            AgUiEvent::StateDelta {
                timestamp,
                mut payload,
            } => {
                payload.delta = redacted_delta(&payload.delta, redaction);
                AgUiEvent::StateDelta { timestamp, payload }
            },
            AgUiEvent::Custom { timestamp, payload } => AgUiEvent::Custom {
                timestamp,
                payload: Box::new(redacted_custom(&payload, redaction)),
            },
            other => other,
        };
        Self {
            seq: raw.seq,
            turn: raw.turn,
            event: ClientEvent(event),
        }
    }
}

fn redacted_delta(
    delta: &[JsonPatchOperation],
    redaction: &impl ArgumentRedaction,
) -> Vec<JsonPatchOperation> {
    serde_json::to_value(delta)
        .ok()
        .map(|raw| redaction.redact_value(&raw))
        .and_then(|redacted| serde_json::from_value(redacted).ok())
        .unwrap_or_default()
}

fn redacted_custom(payload: &CustomPayload, redaction: &impl ArgumentRedaction) -> CustomPayload {
    let raw = serde_json::to_value(payload).unwrap_or(Value::Null);
    let name = raw
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if name == SessionEventName::EngineChanged.as_str() {
        return CustomPayload::Generic(GenericCustomPayload {
            name,
            value: Value::Object(serde_json::Map::new()),
        });
    }
    let value = redaction.redact_value(raw.get("value").unwrap_or(&Value::Null));
    CustomPayload::Generic(GenericCustomPayload { name, value })
}
