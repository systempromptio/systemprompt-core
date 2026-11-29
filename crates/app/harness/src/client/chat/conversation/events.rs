//! Folding the observed session events into the conversation: text deltas
//! into messages and tool activity, each new one placed in the transcript,
//! the calls held for approval, and a messages snapshot, in log order, each
//! event once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::sessions::SessionCustomEvent;

use super::snapshot::apply_snapshot;
use super::{ChatMessage, ConversationState, HeldCall, ToolActivity, TranscriptEntry};
use crate::client::core::{ObservedEvent, Phase};

pub(super) fn absorb(state: &mut ConversationState, event: &ObservedEvent) {
    if state.cursor.is_some_and(|last| event.seq <= last) {
        return;
    }
    state.cursor = Some(event.seq);
    state.events.push(event.clone());
    state.phase = Phase::Content;
    match event.agui() {
        AgUiEvent::TextMessageStart { payload, .. } => push_message(
            state,
            ChatMessage {
                message_id: payload.message_id.clone(),
                role: payload.role,
                text: String::new(),
                complete: false,
            },
        ),
        AgUiEvent::TextMessageContent { payload, .. } => {
            if let Some(message) = message(state, &payload.message_id) {
                message.text.push_str(&payload.delta);
            }
        },
        AgUiEvent::TextMessageEnd { payload, .. } => {
            if let Some(message) = message(state, &payload.message_id) {
                message.complete = true;
            }
        },
        AgUiEvent::ToolCallStart { payload, .. } => push_tool(
            state,
            ToolActivity {
                tool_call_id: payload.tool_call_id.clone(),
                name: payload.tool_call_name.clone(),
                arguments: String::new(),
                finished: false,
                has_result: false,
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
        AgUiEvent::ToolCallResult { payload, .. } => {
            if let Some(tool) = tool(state, &payload.tool_call_id) {
                tool.has_result = true;
            }
        },
        AgUiEvent::MessagesSnapshot { payload, .. } => apply_snapshot(state, &payload.messages),
        AgUiEvent::Custom { payload, .. } => hold(state, payload),
        _ => {},
    }
}

pub(super) fn push_message(state: &mut ConversationState, message: ChatMessage) {
    state.transcript.push(TranscriptEntry::Message {
        index: state.messages.len(),
    });
    state.messages.push(message);
}

pub(super) fn push_tool(state: &mut ConversationState, tool: ToolActivity) {
    state.transcript.push(TranscriptEntry::Tool {
        index: state.tools.len(),
    });
    state.tools.push(tool);
}

/// A custom event naming a held call adds it to `held` or, decided,
/// removes it. Any other custom event, or one whose served value is not the
/// contract's, changes nothing.
fn hold(state: &mut ConversationState, payload: &CustomPayload) {
    let decoded = serde_json::to_value(payload)
        .ok()
        .and_then(|raw| serde_json::from_value::<SessionCustomEvent>(raw).ok());
    match decoded {
        Some(SessionCustomEvent::ApprovalRequested(requested)) => {
            let view = requested.approval;
            if !state.held.iter().any(|held| held.call_id == view.call_id) {
                state.held.push(HeldCall {
                    call_id: view.call_id,
                    tool: view.tool,
                    summary: view.summary,
                    requested_at: view.requested_at,
                    expires_at: view.expires_at,
                });
            }
        },
        Some(SessionCustomEvent::ApprovalDecided(decided)) => {
            state.held.retain(|held| held.call_id != decided.call_id);
        },
        Some(_) | None => {},
    }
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
