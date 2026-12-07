//! Marking a snapshot's messages with what the log recorded of them
//! ([`SnapshotMarks`]): when each text message started and ended, when each
//! tool call started and was answered, whether it failed or was refused,
//! the child session it started, and how the step that ended each text
//! message finished. A message the log holds nothing for, and a tool
//! result, is left as stored.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use serde_json::{Map, Value};
use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::sessions::{SessionCustomEvent, SessionEventName, SnapshotMarks};

use super::super::error::SessionsResult;
use super::SessionService;

const MARKING_TYPES: &[&str] = &[
    "TEXT_MESSAGE_START",
    "TEXT_MESSAGE_END",
    "TOOL_CALL_START",
    "TOOL_CALL_RESULT",
];

const MARKING_NAMES: &[SessionEventName] = &[
    SessionEventName::ToolOutput,
    SessionEventName::StepFinished,
    SessionEventName::SubtaskStarted,
    SessionEventName::ToolDenied,
];

impl SessionService {
    // JSON: the transcript's client parts are AG-UI messages.
    pub(super) async fn mark_parts(
        &self,
        context_id: &ContextId,
        through: i64,
        parts: &mut [Value],
    ) -> SessionsResult<()> {
        let marking: Vec<String> = MARKING_TYPES.iter().map(|t| (*t).to_owned()).collect();
        let names: Vec<String> = MARKING_NAMES
            .iter()
            .map(|name| name.as_str().to_owned())
            .collect();
        let marks = Marks::read(
            self.repo
                .list_marking_events_through(
                    context_id,
                    &marking,
                    &names,
                    through,
                )
                .await?,
        );
        for part in parts.iter_mut() {
            marks.apply(part);
        }
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Marks {
    texts: HashMap<String, SnapshotMarks>,
    calls: HashMap<String, SnapshotMarks>,
}

impl Marks {
    // JSON: stored AG-UI events, as the log holds them.
    fn read(events: Vec<Value>) -> Self {
        let mut marks = Self::default();
        for raw in events {
            if let Ok(event) = serde_json::from_value::<AgUiEvent>(raw) {
                marks.note(&event);
            }
        }
        marks
    }

    fn note(&mut self, event: &AgUiEvent) {
        match event {
            AgUiEvent::TextMessageStart { timestamp, payload } => {
                entry(&mut self.texts, payload.message_id.as_str()).created_at = Some(*timestamp);
            },
            AgUiEvent::TextMessageEnd { timestamp, payload } => {
                entry(&mut self.texts, payload.message_id.as_str()).completed_at = Some(*timestamp);
            },
            AgUiEvent::ToolCallStart { timestamp, payload } => {
                entry(&mut self.calls, payload.tool_call_id.as_str()).created_at = Some(*timestamp);
            },
            AgUiEvent::ToolCallResult { timestamp, payload } => {
                entry(&mut self.calls, payload.tool_call_id.as_str()).completed_at =
                    Some(*timestamp);
            },
            AgUiEvent::Custom { payload, .. } => self.custom(payload),
            _ => {},
        }
    }

    fn custom(&mut self, payload: &CustomPayload) {
        let CustomPayload::Generic(generic) = payload else {
            return;
        };
        let decoded = serde_json::to_value(generic)
            .and_then(serde_json::from_value::<SessionCustomEvent>);
        match decoded {
            Ok(SessionCustomEvent::ToolOutput(output)) => {
                entry(&mut self.calls, output.tool_call_id.as_str()).failed = Some(output.failed);
            },
            Ok(SessionCustomEvent::StepFinished(step)) => {
                for id in &step.text_message_ids {
                    let marks = entry(&mut self.texts, id.as_str());
                    marks.usage = Some(step.usage);
                    marks.model.clone_from(&step.model);
                    marks.finish = Some(step.reason.clone());
                }
            },
            Ok(SessionCustomEvent::SubtaskStarted(started)) => {
                if let Some(call) = &started.tool_call_id {
                    let marks = entry(&mut self.calls, call.as_str());
                    marks.child_session = Some(started.child_session.clone());
                    marks.child_agent.clone_from(&started.agent);
                    marks.child_description.clone_from(&started.description);
                }
            },
            Ok(SessionCustomEvent::ToolDenied(refused)) => {
                entry(&mut self.calls, refused.tool_call_id.as_str()).denied = Some(true);
            },
            _ => {},
        }
    }

    // JSON: a client part is an AG-UI message.
    fn apply(&self, message: &mut Value) {
        let Some(object) = message.as_object_mut() else {
            return;
        };
        if object.contains_key("toolCallId") {
            return;
        }
        if let Some(Value::Array(calls)) = object.get_mut("toolCalls") {
            for call in calls {
                if let Some(entry) = call.as_object_mut() {
                    stamp(&self.calls, entry);
                }
            }
            return;
        }
        stamp(&self.texts, object);
    }
}

fn entry<'a>(held: &'a mut HashMap<String, SnapshotMarks>, id: &str) -> &'a mut SnapshotMarks {
    held.entry(id.to_owned()).or_default()
}

// JSON: an AG-UI message or tool-call entry, marked in place.
fn stamp(held: &HashMap<String, SnapshotMarks>, object: &mut Map<String, Value>) {
    let Some(marks) = object
        .get("id")
        .and_then(Value::as_str)
        .and_then(|id| held.get(id))
    else {
        return;
    };
    if let Ok(Value::Object(fields)) = serde_json::to_value(marks) {
        object.extend(fields);
    }
}
