//! How the session projection writes a finished tool call whole with its output
//! and the references it declared.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_engine::store::{CallId as EngineCallId, PartId};
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, ToolCallArgsPayload, ToolCallEndPayload, ToolCallResultPayload,
    ToolCallStartPayload,
};
use systemprompt_models::session::ToolState;
use systemprompt_models::sessions::{
    REFERENCES_STEP_KEY, ReferencesRecordedPayload, RemoteRoleLine, SessionCustomEvent,
    SessionReference, ToolOutputPayload,
};

use super::super::{SessionProjection, custom, event};

pub(super) fn recorded(
    references: Vec<SessionReference>,
    call: Option<AiToolCallId>,
) -> Vec<RemoteRoleLine> {
    if references.is_empty() {
        return Vec::new();
    }
    custom(&SessionCustomEvent::ReferencesRecorded(
        ReferencesRecordedPayload {
            references,
            tool_call_id: call,
        },
    ))
}

impl SessionProjection {
    pub(super) fn tool(
        &mut self,
        part: &PartId,
        call_id: &EngineCallId,
        tool: &str,
        state: &ToolState,
    ) -> Vec<RemoteRoleLine> {
        let (input, result, failed) = match state {
            ToolState::Completed { input, output, .. } => (input, output, false),
            ToolState::Error { input, error, .. } => (input, error, true),
            ToolState::Pending { .. } | ToolState::Running { .. } => return Vec::new(),
        };
        let declared = match state {
            ToolState::Completed { metadata, .. } => {
                SessionReference::declared(metadata.get(REFERENCES_STEP_KEY))
            },
            _ => Vec::new(),
        };
        if !self.tools.insert(part.clone()) {
            return Vec::new();
        }
        let tool_call_id = AiToolCallId::new(call_id.as_str());
        let references = recorded(declared, Some(tool_call_id.clone()));
        let now = Utc::now();
        let output = custom(&SessionCustomEvent::ToolOutput(ToolOutputPayload {
            tool_call_id: tool_call_id.clone(),
            tool: tool.to_owned(),
            output: result.clone(),
            failed,
        }));
        let mut lines = vec![
            event(AgUiEvent::ToolCallStart {
                timestamp: now,
                payload: ToolCallStartPayload {
                    tool_call_id: tool_call_id.clone(),
                    tool_call_name: tool.to_owned(),
                    parent_message_id: None,
                },
            }),
            event(AgUiEvent::ToolCallArgs {
                timestamp: now,
                payload: ToolCallArgsPayload {
                    tool_call_id: tool_call_id.clone(),
                    delta: input.to_string(),
                },
            }),
            event(AgUiEvent::ToolCallEnd {
                timestamp: now,
                payload: ToolCallEndPayload {
                    tool_call_id: tool_call_id.clone(),
                },
            }),
            event(AgUiEvent::ToolCallResult {
                timestamp: now,
                payload: ToolCallResultPayload {
                    message_id: MessageId::new(format!("{}-result", part.as_str())),
                    tool_call_id,
                    content: serde_json::Value::String(result.clone()),
                    role: MessageRole::Tool,
                },
            }),
        ];
        lines.extend(output);
        lines.extend(references);
        lines
    }
}
