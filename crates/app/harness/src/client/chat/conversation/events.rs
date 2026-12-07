//! Folding the observed session events into the conversation: text deltas
//! into messages and tool activity, each new one placed in the transcript,
//! the calls held for approval and widening, the questions and desk requests
//! waiting for an answer, the todo list, reasoning, tool output and artifacts,
//! and a messages snapshot, in log order, each event once. A message and a
//! tool call take their times from the events' timestamps, and a tool call
//! its failure from its `tool_output`, as a snapshot's marks carry them. A `RUN_ERROR`
//! after a message this conversation sent records `SendFault::RunFailed`, so
//! `Retry` re-sends that message. The raw events
//! kept beside the folded state are the last `MAX_KEPT_EVENTS`: a long reply
//! is one event per token, and everything a view draws is already folded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload, MessageRole, TextMessageContentPayload};
use systemprompt_models::sessions::{
    DeskRequestedPayload, QuestionAskedPayload, ReasoningPayload, SessionCustomEvent,
};

use super::snapshot::apply_snapshot;
use super::{
    ArtifactRef, ChatMessage, ConversationState, DeskRequest, HeldCall, PendingQuestion, Reasoning,
    SendFault, ToolActivity, ToolOutput, TranscriptEntry,
};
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

pub(super) fn push_tool(state: &mut ConversationState, tool: ToolActivity) {
    state.transcript.push(TranscriptEntry::Tool {
        index: state.tools.len(),
    });
    state.tools.push(tool);
}

fn hold(state: &mut ConversationState, payload: &CustomPayload) {
    let named = serde_json::to_value(payload)
        .ok()
        .and_then(|raw| serde_json::from_value::<SessionCustomEvent>(raw).ok());
    match named {
        Some(SessionCustomEvent::ApprovalRequested(requested)) => {
            let view = requested.approval;
            if !state.held.iter().any(|held| held.call_id == view.call_id) {
                state.held.push(HeldCall {
                    call_id: view.call_id,
                    tool: view.tool,
                    target: view.target,
                    summary: view.summary,
                    requested_at: view.requested_at,
                    expires_at: view.expires_at,
                });
            }
        },
        Some(SessionCustomEvent::ApprovalDecided(decided)) => {
            state.held.retain(|held| held.call_id != decided.call_id);
            state
                .widening
                .retain(|request| request.call_id != decided.call_id);
        },
        Some(SessionCustomEvent::WideningRequested(request)) => {
            if !state
                .widening
                .iter()
                .any(|held| held.call_id == request.call_id)
            {
                state.widening.push(request);
            }
        },
        Some(event) => fold(state, event),
        None => {},
    }
}

fn fold(state: &mut ConversationState, event: SessionCustomEvent) {
    match event {
        SessionCustomEvent::QuestionAsked(asked) => ask(state, asked),
        SessionCustomEvent::QuestionAnswered(answered) => {
            state
                .questions
                .retain(|held| held.question_id != answered.question_id);
        },
        SessionCustomEvent::TodosUpdated(todos) => match serde_json::from_value(todos.todos) {
            Ok(read) => state.todos = read,
            Err(error) => tracing::warn!(%error, "a todo list could not be read"),
        },
        SessionCustomEvent::Reasoning(reasoning) => reason(state, reasoning),
        SessionCustomEvent::ToolOutput(output) => {
            if let Some(activity) = tool(state, &output.tool_call_id) {
                activity.failed = Some(output.failed);
            }
            state
                .outputs
                .retain(|held| held.tool_call_id != output.tool_call_id);
            state.outputs.push(ToolOutput {
                tool_call_id: output.tool_call_id,
                tool: output.tool,
                output: output.output,
                failed: output.failed,
            });
        },
        SessionCustomEvent::ArtifactUpdated(artifact) => {
            state
                .artifacts
                .retain(|held| held.artifact_id != artifact.artifact_id);
            let body = artifact.body.and_then(|body| {
                serde_json::from_value(body)
                    .inspect_err(|error| {
                        tracing::warn!(artifact = %artifact.artifact_id, %error, "an artifact body could not be read");
                    })
                    .ok()
            });
            state.artifacts.push(ArtifactRef {
                artifact_id: artifact.artifact_id,
                kind: artifact.kind,
                title: artifact.title,
                version: artifact.version,
                body,
            });
        },
        SessionCustomEvent::DeskRequested(requested) => request_desk(state, requested),
        SessionCustomEvent::DeskWithdrawn(withdrawn) => {
            state
                .desk
                .retain(|held| held.request_id != withdrawn.request_id);
        },
        SessionCustomEvent::SessionOpened(_)
        | SessionCustomEvent::ApprovalRequested(_)
        | SessionCustomEvent::ApprovalDecided(_)
        | SessionCustomEvent::WideningRequested(_)
        | SessionCustomEvent::ControlApplied(_)
        | SessionCustomEvent::DeviceOffline(_)
        | SessionCustomEvent::DeviceOnline(_)
        | SessionCustomEvent::PermissionReplied(_) => {},
    }
}

fn ask(state: &mut ConversationState, asked: QuestionAskedPayload) {
    if state
        .questions
        .iter()
        .any(|held| held.question_id == asked.question_id)
    {
        return;
    }
    match serde_json::from_value(asked.questions) {
        Ok(questions) => state.questions.push(PendingQuestion {
            question_id: asked.question_id,
            questions,
        }),
        Err(error) => {
            tracing::warn!(question = %asked.question_id, %error, "a question request could not be read");
        },
    }
}

fn reason(state: &mut ConversationState, reasoning: ReasoningPayload) {
    match state
        .reasoning
        .iter_mut()
        .find(|held| held.part_id == reasoning.part_id)
    {
        Some(held) => held.text = reasoning.text,
        None => state.reasoning.push(Reasoning {
            part_id: reasoning.part_id,
            text: reasoning.text,
        }),
    }
}

fn request_desk(state: &mut ConversationState, requested: DeskRequestedPayload) {
    if state
        .desk
        .iter()
        .any(|held| held.request_id == requested.request_id)
    {
        return;
    }
    let summary = requested
        .request
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    state.desk.push(DeskRequest {
        request_id: requested.request_id,
        summary,
        request: requested.request,
    });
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
