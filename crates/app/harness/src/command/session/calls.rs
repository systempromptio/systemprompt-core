//! How the session projection writes what a part says of a call beyond its
//! output: the child session a sub-task started, from a sub-task part or
//! from the `session_id` a tool call's metadata names, once per part.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::AiToolCallId;
use systemprompt_models::session::transcript::{child_session, metadata_text};
use systemprompt_models::session::{Part, PartBody, ToolState};
use systemprompt_models::sessions::{RemoteRoleLine, SessionCustomEvent, SubtaskStartedPayload};

use super::{SessionProjection, custom};

fn title(state: &ToolState) -> Option<String> {
    let title = match state {
        ToolState::Running { title, .. } => title.clone(),
        ToolState::Completed { title, .. } => Some(title.clone()),
        ToolState::Pending { .. } | ToolState::Error { .. } => None,
    };
    title.filter(|title| !title.is_empty())
}

fn named(text: &str) -> Option<String> {
    Some(text.to_owned()).filter(|text| !text.is_empty())
}

impl SessionProjection {
    pub(super) fn subtask(&mut self, part: &Part) -> Vec<RemoteRoleLine> {
        let started = match &part.body {
            PartBody::Subtask {
                agent,
                description,
                child_session: Some(child),
                ..
            } => SubtaskStartedPayload {
                part_id: part.id.clone(),
                child_session: child.clone(),
                tool_call_id: None,
                agent: named(agent),
                description: named(description),
            },
            PartBody::Tool { call_id, state, .. } => {
                let Some(child) = child_session(state) else {
                    return Vec::new();
                };
                SubtaskStartedPayload {
                    part_id: part.id.clone(),
                    child_session: child,
                    tool_call_id: Some(AiToolCallId::new(call_id.as_str())),
                    agent: metadata_text(state, "agent").map(str::to_owned),
                    description: title(state),
                }
            },
            _ => return Vec::new(),
        };
        if !self.subtasks.insert(part.id.clone()) {
            return Vec::new();
        }
        custom(&SessionCustomEvent::SubtaskStarted(started))
    }
}
