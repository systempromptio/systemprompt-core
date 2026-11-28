//! The transcript: a session's messages as first-class parts, derived from
//! the log as each part completes.
//!
//! A part is written when its last event is appended: a text message at
//! `TEXT_MESSAGE_END` (its content is the message's content deltas in log
//! order), a tool call at `TOOL_CALL_END` (its name from `TOOL_CALL_START`,
//! its arguments the argument deltas), a tool result at `TOOL_CALL_RESULT`.
//! Every completing event writes exactly one part, so the parts of a session,
//! in `(turn, position)` order, are its completing events in log order. The
//! AG-UI vocabulary core defines has no reasoning events, so no part is
//! `reasoning`.
//!
//! Each part is an AG-UI message, typed here; the client's copy is the same
//! message through the [`ArgumentRedaction`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::{AgUiEvent, MessageRole, ToolCallResultPayload};
use systemprompt_models::sessions::ArgumentRedaction;

/// The kind of a transcript part, as `session_transcript.part_kind` holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartKind {
    Text,
    ToolCall,
    ToolResult,
}

impl PartKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::ToolCall => "tool_call",
            Self::ToolResult => "tool_result",
        }
    }
}

#[must_use]
pub(crate) const fn role_str(role: MessageRole) -> &'static str {
    match role {
        MessageRole::User => "user",
        MessageRole::Assistant => "assistant",
        MessageRole::System => "system",
        MessageRole::Tool => "tool",
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextMessage {
    pub id: String,
    pub role: MessageRole,
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolCallType {
    Function,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallFunction {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub call_type: ToolCallType,
    pub function: ToolCallFunction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallMessage {
    pub id: String,
    pub role: MessageRole,
    pub tool_calls: Vec<ToolCallEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResultMessage {
    pub id: String,
    pub role: MessageRole,
    // JSON: AG-UI tool results are free-form.
    pub content: Value,
    pub tool_call_id: String,
}

/// One AG-UI message of the transcript.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TranscriptMessage {
    ToolCall(ToolCallMessage),
    ToolResult(ToolResultMessage),
    Text(TextMessage),
}

/// One row of `session_transcript`, before its position is assigned.
#[derive(Debug, Clone, PartialEq)]
pub struct TranscriptPart {
    pub message_id: MessageId,
    pub role: MessageRole,
    pub kind: PartKind,
    pub call_id: Option<AiToolCallId>,
    pub message: TranscriptMessage,
}

impl TranscriptPart {
    /// The client's copy: the message with every tool-call argument redacted.
    // JSON: the AG-UI message as stored in `client_part`.
    pub fn client_message(
        &self,
        redaction: &impl ArgumentRedaction,
    ) -> Result<Value, serde_json::Error> {
        Ok(redaction.redact_message(&serde_json::to_value(&self.message)?))
    }
}

/// The part an appended event completes, if any, and what to read back to
/// build it.
#[derive(Debug, Clone)]
pub(crate) enum Completion {
    Text { message_id: MessageId },
    ToolCall { tool_call_id: AiToolCallId },
    ToolResult(ToolCallResultPayload),
}

/// The log event types a completion reads back from its turn.
pub(crate) const TEXT_SOURCES: &[&str] = &["TEXT_MESSAGE_START", "TEXT_MESSAGE_CONTENT"];
pub(crate) const TOOL_CALL_SOURCES: &[&str] = &["TOOL_CALL_START", "TOOL_CALL_ARGS"];
/// The log event types that complete a part.
pub(crate) const COMPLETING: &[&str] = &["TEXT_MESSAGE_END", "TOOL_CALL_END", "TOOL_CALL_RESULT"];

#[must_use]
pub(crate) fn completion_of(event: &AgUiEvent) -> Option<Completion> {
    match event {
        AgUiEvent::TextMessageEnd { payload, .. } => Some(Completion::Text {
            message_id: payload.message_id.clone(),
        }),
        AgUiEvent::ToolCallEnd { payload, .. } => Some(Completion::ToolCall {
            tool_call_id: payload.tool_call_id.clone(),
        }),
        AgUiEvent::ToolCallResult { payload, .. } => Some(Completion::ToolResult(payload.clone())),
        _ => None,
    }
}

/// The text part of `message_id` from the start and content events of its
/// turn, in log order. A message whose start is missing is an assistant
/// message.
#[must_use]
pub(crate) fn text_part(message_id: &MessageId, turn_events: &[AgUiEvent]) -> TranscriptPart {
    let mut role = MessageRole::Assistant;
    let mut content = String::new();
    for event in turn_events {
        match event {
            AgUiEvent::TextMessageStart { payload, .. }
                if payload.message_id == *message_id =>
            {
                role = payload.role;
            },
            AgUiEvent::TextMessageContent { payload, .. }
                if payload.message_id == *message_id =>
            {
                content.push_str(&payload.delta);
            },
            _ => {},
        }
    }
    TranscriptPart {
        message_id: message_id.clone(),
        role,
        kind: PartKind::Text,
        call_id: None,
        message: TranscriptMessage::Text(TextMessage {
            id: message_id.as_str().to_owned(),
            role,
            content,
        }),
    }
}

/// The tool-call part of `tool_call_id` from the start and argument events
/// of its turn, in log order. Its message id is the start's parent message,
/// or the call id when the start names none.
#[must_use]
pub(crate) fn tool_call_part(tool_call_id: &AiToolCallId, turn_events: &[AgUiEvent]) -> TranscriptPart {
    let mut name = String::new();
    let mut message_id = MessageId::new(tool_call_id.as_str());
    let mut arguments = String::new();
    for event in turn_events {
        match event {
            AgUiEvent::ToolCallStart { payload, .. }
                if payload.tool_call_id == *tool_call_id =>
            {
                name.clone_from(&payload.tool_call_name);
                if let Some(parent) = &payload.parent_message_id {
                    message_id.clone_from(parent);
                }
            },
            AgUiEvent::ToolCallArgs { payload, .. }
                if payload.tool_call_id == *tool_call_id =>
            {
                arguments.push_str(&payload.delta);
            },
            _ => {},
        }
    }
    TranscriptPart {
        message_id: message_id.clone(),
        role: MessageRole::Assistant,
        kind: PartKind::ToolCall,
        call_id: Some(tool_call_id.clone()),
        message: TranscriptMessage::ToolCall(ToolCallMessage {
            id: message_id.as_str().to_owned(),
            role: MessageRole::Assistant,
            tool_calls: vec![ToolCallEntry {
                id: tool_call_id.as_str().to_owned(),
                call_type: ToolCallType::Function,
                function: ToolCallFunction { name, arguments },
            }],
        }),
    }
}

#[must_use]
pub(crate) fn tool_result_part(payload: &ToolCallResultPayload) -> TranscriptPart {
    TranscriptPart {
        message_id: payload.message_id.clone(),
        role: MessageRole::Tool,
        kind: PartKind::ToolResult,
        call_id: Some(payload.tool_call_id.clone()),
        message: TranscriptMessage::ToolResult(ToolResultMessage {
            id: payload.message_id.as_str().to_owned(),
            role: MessageRole::Tool,
            content: payload.content.clone(),
            tool_call_id: payload.tool_call_id.as_str().to_owned(),
        }),
    }
}
