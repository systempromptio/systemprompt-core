//! Folding a session's typed custom events into the conversation: the calls
//! held for approval and widening, the questions and desk requests waiting
//! for an answer, the todo list, reasoning, tool output, artifacts and how
//! each model step ended, the sub-tasks it started and the calls refused. A
//! custom event this build does not know does not decode and is skipped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::agui::CustomPayload;
use systemprompt_models::sessions::{
    DeskRequestedPayload, QuestionAskedPayload, ReasoningPayload, SessionCustomEvent,
    StepFinishedPayload, SubtaskStartedPayload,
};

use super::events::{message, tool};
use super::{
    ArtifactRef, ConversationState, DeskRequest, HeldCall, PendingQuestion, Reasoning, Subtask,
    ToolOutput,
};

pub(super) fn hold(state: &mut ConversationState, payload: &CustomPayload) {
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
        SessionCustomEvent::StepFinished(step) => finish(state, &step),
        SessionCustomEvent::SubtaskStarted(started) => subtask(state, started),
        SessionCustomEvent::ReferencesRecorded(recorded) => {
            state.references.record_all(recorded.references);
        },
        SessionCustomEvent::ToolDenied(refused) => {
            if let Some(activity) = tool(state, &refused.tool_call_id) {
                activity.denied = Some(true);
            }
        },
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
        | SessionCustomEvent::PermissionReplied(_)
        | SessionCustomEvent::EngineChanged(_) => {},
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

fn finish(state: &mut ConversationState, step: &StepFinishedPayload) {
    for id in &step.text_message_ids {
        if let Some(message) = message(state, id) {
            message.usage = Some(step.usage);
            message.model.clone_from(&step.model);
            message.finish = Some(step.reason.clone());
        }
    }
}

fn subtask(state: &mut ConversationState, started: SubtaskStartedPayload) {
    if let Some(call) = &started.tool_call_id
        && let Some(activity) = tool(state, call)
    {
        activity.child_session = Some(started.child_session.clone());
        activity.child_context.clone_from(&started.child_context);
    }
    if let Some(held) = state
        .subtasks
        .iter_mut()
        .find(|held| held.child_session == started.child_session)
    {
        if held.child_context.is_none() {
            held.child_context = started.child_context;
        }
        return;
    }
    state.subtasks.push(Subtask {
        child_session: started.child_session,
        tool_call_id: started.tool_call_id,
        agent: started.agent,
        description: started.description,
        child_context: started.child_context,
    });
}
