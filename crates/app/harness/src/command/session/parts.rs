//! How the session projection writes one stored part or streamed delta:
//! assistant text as a start, deltas and an end, a finished tool call whole
//! with its output, reasoning as it grows, a step's end, and each artifact
//! version once from its part and once, with its body, from the store's write.
//! What a finished tool call declared it references, and each artifact
//! version the first time it is seen, is written as `references_recorded`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_engine::store::{CallId as EngineCallId, PartId};
use systemprompt_identifiers::{AiToolCallId, MessageId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, TextMessageContentPayload, TextMessageEndPayload,
    TextMessageStartPayload, ToolCallArgsPayload, ToolCallEndPayload, ToolCallResultPayload,
    ToolCallStartPayload,
};
use systemprompt_models::session::{
    Artifact, ArtifactId, Message, MessageWithParts, Part, PartBody, Role, ToolState,
};
use systemprompt_models::sessions::{
    ARTIFACT_REFERENCE_KIND, ArtifactUpdatedPayload, REFERENCES_STEP_KEY, ReasoningPayload,
    ReferenceRelation, ReferencesRecordedPayload, RemoteRoleLine, SessionCustomEvent,
    SessionReference, ToolOutputPayload,
};

use super::calls::denial;
use super::{SessionProjection, custom, event, message_id};

fn recorded(references: Vec<SessionReference>, call: Option<AiToolCallId>) -> Vec<RemoteRoleLine> {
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

fn artifact_reference(id: &ArtifactId, title: &str, version: u32) -> Vec<RemoteRoleLine> {
    let reference = SessionReference {
        kind: ARTIFACT_REFERENCE_KIND.to_owned(),
        id: id.as_str().to_owned(),
        title: title.to_owned(),
        relation: if version <= 1 {
            ReferenceRelation::Made
        } else {
            ReferenceRelation::Changed
        },
    };
    recorded(reference.admitted().into_iter().collect(), None)
}

fn content(part: &PartId, delta: &str) -> RemoteRoleLine {
    event(AgUiEvent::TextMessageContent {
        timestamp: Utc::now(),
        payload: TextMessageContentPayload {
            message_id: message_id(part),
            delta: delta.to_owned(),
        },
    })
}

impl SessionProjection {
    pub(super) fn part(&mut self, part: &Part) -> Vec<RemoteRoleLine> {
        match &part.body {
            PartBody::Text {
                text,
                synthetic: false,
            } if self.roles.get(&part.message_id) == Some(&Role::Assistant) => {
                self.text(&part.id, text)
            },
            PartBody::Tool {
                call_id,
                tool,
                state,
            } => {
                let mut lines = self.subtask(part);
                let settled = self.tool(&part.id, call_id, tool, state);
                if !settled.is_empty() {
                    lines.extend(settled);
                    lines.extend(denial(AiToolCallId::new(call_id.as_str()), state));
                }
                lines
            },
            PartBody::Subtask { .. } => self.subtask(part),
            PartBody::StepFinish { reason, usage, .. } => self.finish(part, *reason, usage),
            PartBody::Reasoning { text, .. } => self.reasoning(&part.id, text),
            PartBody::Artifact {
                artifact_id,
                kind,
                title,
                version,
            } => {
                if !self.artifacts.insert((artifact_id.clone(), *version)) {
                    return Vec::new();
                }
                let mut lines = custom(&SessionCustomEvent::ArtifactUpdated(
                    ArtifactUpdatedPayload {
                        artifact_id: artifact_id.clone(),
                        kind: kind.as_str().to_owned(),
                        title: title.clone(),
                        version: *version,
                        body: None,
                    },
                ));
                lines.extend(artifact_reference(artifact_id, title, *version));
                lines
            },
            _ => Vec::new(),
        }
    }

    pub(super) fn artifact(&mut self, artifact: &Artifact) -> Vec<RemoteRoleLine> {
        let key = (artifact.id.clone(), artifact.version);
        if !self.bodies.insert(key.clone()) {
            return Vec::new();
        }
        let first = self.artifacts.insert(key);
        let mut lines = custom(&SessionCustomEvent::ArtifactUpdated(
            ArtifactUpdatedPayload {
                artifact_id: artifact.id.clone(),
                kind: artifact.kind().as_str().to_owned(),
                title: artifact.title.clone(),
                version: artifact.version,
                body: ArtifactUpdatedPayload::capped_body(&artifact.body),
            },
        ));
        if first {
            lines.extend(artifact_reference(
                &artifact.id,
                &artifact.title,
                artifact.version,
            ));
        }
        lines
    }

    fn text(&mut self, part: &PartId, text: &str) -> Vec<RemoteRoleLine> {
        if self.ended.contains(part) {
            return Vec::new();
        }
        let mut lines = Vec::new();
        let sent = self.open.get(part).copied().unwrap_or_else(|| {
            lines.push(event(AgUiEvent::TextMessageStart {
                timestamp: Utc::now(),
                payload: TextMessageStartPayload {
                    message_id: message_id(part),
                    role: MessageRole::Assistant,
                },
            }));
            0
        });
        if let Some(delta) = text.get(sent..).filter(|delta| !delta.is_empty()) {
            lines.push(content(part, delta));
        }
        let reached = if text.is_char_boundary(sent) {
            text.len().max(sent)
        } else {
            sent
        };
        self.open.insert(part.clone(), reached);
        lines
    }

    pub(super) fn delta(&mut self, part: &PartId, delta: &str, len: usize) -> Vec<RemoteRoleLine> {
        let Some(sent) = self.open.get(part).copied() else {
            return Vec::new();
        };
        if len <= sent {
            return Vec::new();
        }
        let start = len.saturating_sub(delta.len());
        let Some(rest) = sent.checked_sub(start).and_then(|skip| delta.get(skip..)) else {
            tracing::warn!(part = %part, sent, start, "a text delta starting past the text already sent was skipped");
            return Vec::new();
        };
        self.open.insert(part.clone(), len);
        vec![content(part, rest)]
    }

    pub fn unsettled_text(&self, part: &Part) -> bool {
        matches!(
            part.body,
            PartBody::Text {
                synthetic: false,
                ..
            }
        ) && self.roles.get(&part.message_id) == Some(&Role::Assistant)
            && !self.ended.contains(&part.id)
    }

    pub fn recover(&mut self, messages: &[MessageWithParts]) -> Vec<RemoteRoleLine> {
        let opened_at = self.opened_at;
        let mut lines = Vec::new();
        for entry in messages {
            let known = self.roles.contains_key(entry.message.id());
            let fresh = |part: &Part| known || part.created_at >= opened_at;
            if !known && entry.parts.iter().any(|part| part.created_at >= opened_at) {
                self.remember(&entry.message);
            }
            for part in &entry.parts {
                if fresh(part) && self.unsettled_text(part) {
                    lines.extend(self.part(part));
                }
            }
        }
        lines
    }

    fn reasoning(&mut self, part: &PartId, text: &str) -> Vec<RemoteRoleLine> {
        let sent = self.reasoning.get(part).copied().unwrap_or(0);
        if text.is_empty() || text.len() <= sent {
            return Vec::new();
        }
        self.reasoning.insert(part.clone(), text.len());
        custom(&SessionCustomEvent::Reasoning(ReasoningPayload {
            part_id: part.clone(),
            text: text.to_owned(),
        }))
    }

    pub(super) fn remember(&mut self, message: &Message) {
        let id = message.id().clone();
        if message.role() == Role::Assistant && !message.model().is_empty() {
            self.models.insert(id.clone(), message.model().to_owned());
        }
        self.roles.insert(id, message.role());
    }

    pub(super) fn close(&mut self) -> Vec<RemoteRoleLine> {
        let parts = self.end_open();
        Self::ended(&parts)
    }

    pub(super) fn end_open(&mut self) -> Vec<PartId> {
        let mut parts: Vec<PartId> = self.open.drain().map(|(part, _)| part).collect();
        parts.sort();
        self.ended.extend(parts.iter().cloned());
        parts
    }

    pub(super) fn ended(parts: &[PartId]) -> Vec<RemoteRoleLine> {
        parts
            .iter()
            .map(|part| {
                event(AgUiEvent::TextMessageEnd {
                    timestamp: Utc::now(),
                    payload: TextMessageEndPayload {
                        message_id: message_id(part),
                    },
                })
            })
            .collect()
    }

    fn tool(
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
