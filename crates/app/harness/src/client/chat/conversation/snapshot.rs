//! Applying a `MESSAGES_SNAPSHOT`: the record of the conversation up to
//! that point, as AG-UI messages (text, a tool call, a tool result).
//!
//! The snapshot replaces the messages and tool activity and the transcript
//! becomes its order: a text message is complete, a tool call is finished,
//! and a tool result marks its call as answered. A snapshot can arrive in the
//! middle of a reply: a message or tool call still open keeps its place after
//! the snapshot's record, a message the snapshot holds shorter than the open
//! one keeps the open text and stays open, so the deltas after the snapshot
//! keep extending it and nothing streamed is lost. An open message with no
//! text yet is covered by the snapshot and leaves with the record it
//! replaces; its first delta after the snapshot opens it again. The messages
//! this device sent stay in `sent` but leave the transcript, because the
//! snapshot holds them as the session's own user messages. Live events after it
//! extend the transcript as usual. A message whose shape is not one of the
//! three is skipped. The times, failure and step end an instance marks a
//! message or tool call with ([`SnapshotMarks`]) are taken as the live events
//! would set them, and a tool call's child session joins the sub-tasks once; an
//! instance that sends none leaves them absent.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Deserialize;
use serde_json::Value;
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::MessageRole;
use systemprompt_models::sessions::SnapshotMarks;

use super::events::{push_message, push_tool, tool};
use super::{ChatMessage, ConversationState, Subtask, ToolActivity};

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
    #[serde(flatten)]
    marks: SnapshotMarks,
}

#[derive(Deserialize)]
struct SnapshottedCall {
    id: String,
    function: SnapshottedFunction,
    #[serde(flatten)]
    marks: SnapshotMarks,
}

#[derive(Deserialize)]
struct SnapshottedFunction {
    name: String,
    #[serde(default)]
    arguments: String,
}

// JSON: AG-UI snapshot messages are free-form in the contract.
pub(super) fn apply_snapshot(state: &mut ConversationState, messages: &[Value]) {
    let open_messages: Vec<ChatMessage> = state
        .messages
        .drain(..)
        .filter(|message| !message.complete && !message.text.is_empty())
        .collect();
    let open_tools: Vec<ToolActivity> = state
        .tools
        .drain(..)
        .filter(|tool| !tool.finished)
        .collect();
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
            remember_subtask(state, AiToolCallId::new(call.id.clone()), &call.marks);
            push_tool(
                state,
                ToolActivity {
                    tool_call_id: AiToolCallId::new(call.id),
                    name: call.function.name,
                    arguments: call.function.arguments,
                    finished: true,
                    has_result: false,
                    created_at: call.marks.created_at,
                    completed_at: call.marks.completed_at,
                    failed: call.marks.failed,
                    denied: call.marks.denied,
                    child_session: call.marks.child_session,
                    child_context: call.marks.child_context,
                },
            );
        }
        if let Some(Value::String(text)) = message.content {
            let snapshotted = recorded(
                &open_messages,
                MessageId::new(message.id),
                message.role,
                text,
                message.marks,
            );
            push_message(state, snapshotted);
        }
    }
    reopen(state, open_messages, open_tools);
}

fn recorded(
    open_messages: &[ChatMessage],
    message_id: MessageId,
    role: MessageRole,
    text: String,
    marks: SnapshotMarks,
) -> ChatMessage {
    let streaming = open_messages.iter().find(|open| {
        open.message_id == message_id
            && open.text.len() > text.len()
            && open.text.starts_with(&text)
    });
    streaming.cloned().unwrap_or(ChatMessage {
        message_id,
        role,
        text,
        complete: true,
        created_at: marks.created_at,
        completed_at: marks.completed_at,
        usage: marks.usage,
        model: marks.model,
        finish: marks.finish,
    })
}

fn reopen(
    state: &mut ConversationState,
    open_messages: Vec<ChatMessage>,
    open_tools: Vec<ToolActivity>,
) {
    for open in open_messages {
        if !state
            .messages
            .iter()
            .any(|held| held.message_id == open.message_id)
        {
            push_message(state, open);
        }
    }
    for open in open_tools {
        if !state
            .tools
            .iter()
            .any(|held| held.tool_call_id == open.tool_call_id)
        {
            push_tool(state, open);
        }
    }
}

fn remember_subtask(state: &mut ConversationState, call_id: AiToolCallId, marks: &SnapshotMarks) {
    let Some(child) = &marks.child_session else {
        return;
    };
    if state
        .subtasks
        .iter()
        .any(|held| held.child_session == *child)
    {
        return;
    }
    state.subtasks.push(Subtask {
        child_session: child.clone(),
        tool_call_id: Some(call_id),
        agent: marks.child_agent.clone(),
        description: marks.child_description.clone(),
        child_context: marks.child_context.clone(),
    });
}
