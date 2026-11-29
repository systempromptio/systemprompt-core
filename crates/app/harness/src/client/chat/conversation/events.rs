//! Folding the observed session events into the conversation: text deltas
//! into messages and tool activity, in log order, each event once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.


use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::AgUiEvent;

use super::{ChatMessage, ConversationState, ToolActivity};
use crate::client::core::{ObservedEvent, Phase};

pub(super) fn absorb(state: &mut ConversationState, event: &ObservedEvent) {
    if state.cursor.is_some_and(|last| event.seq <= last) {
        return;
    }
    state.cursor = Some(event.seq);
    state.events.push(event.clone());
    state.phase = Phase::Content;
    match event.agui() {
        AgUiEvent::TextMessageStart { payload, .. } => state.messages.push(ChatMessage {
            message_id: payload.message_id.clone(),
            role: payload.role,
            text: String::new(),
            complete: false,
        }),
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
        AgUiEvent::ToolCallStart { payload, .. } => state.tools.push(ToolActivity {
            tool_call_id: payload.tool_call_id.clone(),
            name: payload.tool_call_name.clone(),
            arguments: String::new(),
            finished: false,
            has_result: false,
        }),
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
        _ => {},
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
