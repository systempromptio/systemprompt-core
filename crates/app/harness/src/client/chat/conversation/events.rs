//! Folding the observed session events into the conversation: text deltas
//! into messages and tool activity, each new one placed in the transcript,
//! the calls held for approval and widening, the questions and desk requests
//! waiting for an answer, the todo list, reasoning, tool output and artifacts,
//! and a messages snapshot, in log order, each event once. A message and a
//! tool call take their times from the events' timestamps, and a tool call
//! its failure from its `tool_output`, as a snapshot's marks carry them. A
//! `RUN_ERROR` after a message this conversation sent records
//! `SendFault::RunFailed`, so `Retry` re-sends that message. The raw events
//! kept beside the folded state are the last `MAX_KEPT_EVENTS`: a long reply
//! is one event per token, and everything a view draws is already folded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::{AgUiEvent, MessageRole, TextMessageContentPayload};

use super::custom::hold;
use super::snapshot::apply_snapshot;
use super::{ChatMessage, ConversationState, SendFault, ToolActivity, TranscriptEntry};
use crate::client::core::{ObservedEvent, Phase};

pub const MAX_KEPT_EVENTS: usize = 256;

pub(super) fn absorb(state: &mut ConversationState, event: &ObservedEvent) {
    if state.cursor.is_some_and(|last| event.seq <= last) {
        return;
    }
    state.cursor = Some(event.seq);
    keep(state, event);
    state.phase = Phase::Content;
    match event.agui() {
        AgUiEvent::TextMessageStart { timestamp, payload } => push_message(
            state,
            ChatMessage {
                message_id: payload.message_id.clone(),
                role: payload.role,
                text: String::new(),
                complete: false,
                created_at: Some(*timestamp),
                completed_at: None,
                usage: None,
                model: None,
                finish: None,
            },
        ),
        AgUiEvent::TextMessageContent { timestamp, payload } => {
            extend_message(state, payload, *timestamp);
        },
        AgUiEvent::TextMessageEnd { timestamp, payload } => {
            if let Some(message) = message(state, &payload.message_id) {
                message.complete = true;
                message.completed_at = Some(*timestamp);
            }
        },
        AgUiEvent::ToolCallStart { timestamp, payload } => push_tool(
            state,
            ToolActivity {
                tool_call_id: payload.tool_call_id.clone(),
                name: payload.tool_call_name.clone(),
                arguments: String::new(),
                finished: false,
                has_result: false,
                created_at: Some(*timestamp),
                completed_at: None,
                failed: None,
                denied: None,
                child_session: None,
                child_context: None,
            },
        ),
        AgUiEvent::ToolCallArgs { payload, .. } => {
            if let Some(tool) = tool(state, &payload.tool_call_id) {
                tool.arguments.push_str(&payload.delta);
            }
        },
        AgUiEvent::ToolCallEnd { payload, .. } => {
            if let Some(tool) = tool(state, &payload.tool_call_id) {
                tool.finished = true;
            }
        },
        AgUiEvent::ToolCallResult { timestamp, payload } => {
            if let Some(tool) = tool(state, &payload.tool_call_id) {
                tool.has_result = true;
                tool.completed_at = Some(*timestamp);
            }
        },
        AgUiEvent::MessagesSnapshot { payload, .. } => apply_snapshot(state, &payload.messages),
        AgUiEvent::Custom { payload, .. } => hold(state, payload),
        AgUiEvent::RunError { payload, .. } if !state.sent.is_empty() => {
            state.sending = false;
            state.send_fault = Some(SendFault::RunFailed {
                message: payload.message.clone(),
            });
        },
        _ => {},
    }
}

fn keep(state: &mut ConversationState, event: &ObservedEvent) {
    state.events.push(event.clone());
    if state.events.len() > MAX_KEPT_EVENTS {
        let excess = state.events.len() - MAX_KEPT_EVENTS;
        state.events.drain(..excess);
    }
}

fn extend_message(
    state: &mut ConversationState,
    payload: &TextMessageContentPayload,
    at: DateTime<Utc>,
) {
    match message(state, &payload.message_id) {
        Some(message) => message.text.push_str(&payload.delta),
        None => push_message(
            state,
            ChatMessage {
                message_id: payload.message_id.clone(),
                role: MessageRole::Assistant,
                text: payload.delta.clone(),
                complete: false,
                created_at: Some(at),
                completed_at: None,
                usage: None,
                model: None,
                finish: None,
            },
        ),
    }
}

pub(super) fn push_message(state: &mut ConversationState, message: ChatMessage) {
    state.transcript.push(TranscriptEntry::Message {
        index: state.messages.len(),
    });
    state.messages.push(message);
}

pub(super) fn push_tool(state: &mut ConversationState, mut tool: ToolActivity) {
    if tool.child_session.is_none()
        && let Some(subtask) = state
            .subtasks
            .iter()
            .find(|subtask| subtask.tool_call_id.as_ref() == Some(&tool.tool_call_id))
    {
        tool.child_session = Some(subtask.child_session.clone());
        tool.child_context.clone_from(&subtask.child_context);
    }
    state.transcript.push(TranscriptEntry::Tool {
        index: state.tools.len(),
    });
    state.tools.push(tool);
}

pub(super) fn message<'a>(
    state: &'a mut ConversationState,
    id: &MessageId,
) -> Option<&'a mut ChatMessage> {
    state
        .messages
        .iter_mut()
        .rev()
        .find(|message| message.message_id == *id)
}

pub(super) fn tool<'a>(
    state: &'a mut ConversationState,
    id: &AiToolCallId,
) -> Option<&'a mut ToolActivity> {
    state
        .tools
        .iter_mut()
        .rev()
        .find(|tool| tool.tool_call_id == *id)
}
