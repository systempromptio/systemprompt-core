//! Applying a `MESSAGES_SNAPSHOT`: the record of the conversation up to
//! that point, as AG-UI messages (text, a tool call, a tool result).
//!
//! The snapshot replaces the messages and tool activity and the transcript
//! becomes its order: a text message is complete, a tool call is finished,
//! and a tool result marks its call as answered. The messages this device
//! sent stay in `sent` but leave the transcript, because the snapshot holds
//! them as the session's own user messages. Live events after it extend the
//! transcript as usual. A message whose shape is not one of the three is
//! skipped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;
use serde_json::Value;
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::MessageRole;

use super::events::{push_message, push_tool, tool};
use super::{ChatMessage, ConversationState, ToolActivity};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshotted {
    id: String,
    role: MessageRole,
    // JSON: an AG-UI message's content is free-form; only a string is text.
    #[serde(default)]
    content: Option<Value>,
    #[serde(default)]
    tool_calls: Vec<SnapshottedCall>,
    #[serde(default)]
    tool_call_id: Option<String>,
}

#[derive(Deserialize)]
struct SnapshottedCall {
    id: String,
    function: SnapshottedFunction,
}

#[derive(Deserialize)]
struct SnapshottedFunction {
    name: String,
    #[serde(default)]
    arguments: String,
}

// JSON: AG-UI snapshot messages are free-form in the contract.
pub(super) fn apply_snapshot(state: &mut ConversationState, messages: &[Value]) {
    state.messages.clear();
    state.tools.clear();
    state.transcript.clear();
    for raw in messages {
        let Ok(message) = serde_json::from_value::<Snapshotted>(raw.clone()) else {
            continue;
        };
        if let Some(call_id) = &message.tool_call_id {
            if let Some(answered) = tool(state, &AiToolCallId::new(call_id.clone())) {
                answered.has_result = true;
            }
            continue;
        }
        for call in message.tool_calls {
            push_tool(
                state,
                ToolActivity {
                    tool_call_id: AiToolCallId::new(call.id),
                    name: call.function.name,
                    arguments: call.function.arguments,
                    finished: true,
                    has_result: false,
                },
            );
        }
        if let Some(Value::String(text)) = message.content {
            push_message(
                state,
                ChatMessage {
                    message_id: MessageId::new(message.id),
                    role: message.role,
                    text,
                    complete: true,
                },
            );
        }
    }
}
