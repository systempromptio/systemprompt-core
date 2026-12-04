//! The session projection of a headless run: the event stream of the
//! `remote` role, written as [`RemoteRoleLine`]s the instance records.
//!
//! The store writes a part each time it grows, so text is projected as a
//! start the first time an assistant text part is seen, one content delta
//! per growth, and an end when its step finishes or the session goes idle.
//! A tool part is projected once, when it has completed or failed: start,
//! arguments, end and result together. A permission request becomes a held
//! call the instance asks the owner about; the run's end becomes the
//! `finished` line. Nothing else a run writes reaches the session record.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use systemprompt_engine::run::RunStatus;
use systemprompt_engine::store::{CallId as EngineCallId, PartId};
use systemprompt_models::session::{Part, PartBody, Role, ToolState};
use systemprompt_identifiers::{AiToolCallId, CallId, MessageId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, RunErrorPayload, TextMessageContentPayload, TextMessageEndPayload,
    TextMessageStartPayload, ToolCallArgsPayload, ToolCallEndPayload, ToolCallResultPayload,
    ToolCallStartPayload,
};
use systemprompt_models::sessions::{RemoteRoleLine, RemoteRoleOutcome};

use crate::command::event::RunEvent;
use crate::command::exit::ExitStatus;

/// What the projection remembers between lines: each message's role, each
/// open text part and how much of it was sent, and the tool parts already
/// projected.
#[derive(Debug, Default)]
pub struct SessionProjection {
    roles: HashMap<systemprompt_identifiers::engine::MessageId, Role>,
    open: HashMap<PartId, usize>,
    tools: HashSet<PartId>,
}

const fn outcome_of(status: ExitStatus) -> RemoteRoleOutcome {
    match status {
        ExitStatus::Completed => RemoteRoleOutcome::Completed,
        ExitStatus::Refused => RemoteRoleOutcome::Refused,
        ExitStatus::TimedOut => RemoteRoleOutcome::TimedOut,
        ExitStatus::Aborted => RemoteRoleOutcome::Aborted,
        ExitStatus::Failed
        | ExitStatus::NotSignedIn
        | ExitStatus::Unavailable
        | ExitStatus::Usage
        | ExitStatus::Internal => RemoteRoleOutcome::Failed,
    }
}

const fn event(event: AgUiEvent) -> RemoteRoleLine {
    RemoteRoleLine::Event { event }
}

fn message_id(part: &PartId) -> MessageId {
    MessageId::new(part.as_str())
}

impl SessionProjection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn project(&mut self, run: &RunEvent) -> Vec<RemoteRoleLine> {
        match run {
            RunEvent::Message { message } => {
                self.roles.insert(message.id().clone(), message.role());
                Vec::new()
            },
            RunEvent::Part { part } => self.part(part),
            RunEvent::PermissionAsked { ask } => vec![RemoteRoleLine::ApprovalAsked {
                call_id: CallId::new(ask.call_id.as_str()),
                permission_id: ask.id.clone(),
                tool: ask.tool.clone(),
                title: ask.title.clone(),
                input: ask.input.clone(),
            }],
            RunEvent::Status {
                status: RunStatus::Idle,
                ..
            } => self.close(),
            RunEvent::Error { message, .. } => {
                let mut lines = self.close();
                lines.push(event(AgUiEvent::RunError {
                    timestamp: Utc::now(),
                    payload: RunErrorPayload {
                        message: message.clone(),
                        code: None,
                    },
                }));
                lines
            },
            RunEvent::Finished {
                outcome, message, ..
            } => {
                let mut lines = self.close();
                lines.push(RemoteRoleLine::Finished {
                    outcome: outcome_of(*outcome),
                    message: message.clone(),
                });
                lines
            },
            RunEvent::Started { .. }
            | RunEvent::Session { .. }
            | RunEvent::Status { .. }
            | RunEvent::MessageRemoved { .. }
            | RunEvent::PartRemoved { .. }
            | RunEvent::Todos { .. }
            | RunEvent::PermissionReplied { .. }
            | RunEvent::QuestionAsked { .. }
            | RunEvent::QuestionAnswered { .. }
            | RunEvent::Lagged { .. }
            | RunEvent::Relaunched { .. } => Vec::new(),
        }
    }

    fn part(&mut self, part: &Part) -> Vec<RemoteRoleLine> {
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
            } => self.tool(&part.id, call_id, tool, state),
            PartBody::StepFinish { .. } => self.close(),
            _ => Vec::new(),
        }
    }

    fn text(&mut self, part: &PartId, text: &str) -> Vec<RemoteRoleLine> {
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
            lines.push(event(AgUiEvent::TextMessageContent {
                timestamp: Utc::now(),
                payload: TextMessageContentPayload {
                    message_id: message_id(part),
                    delta: delta.to_owned(),
                },
            }));
        }
        self.open.insert(part.clone(), text.len().max(sent));
        lines
    }

    fn close(&mut self) -> Vec<RemoteRoleLine> {
        let mut parts: Vec<PartId> = self.open.drain().map(|(part, _)| part).collect();
        parts.sort();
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
        let (input, result) = match state {
            ToolState::Completed { input, output, .. } => (input, output),
            ToolState::Error { input, error, .. } => (input, error),
            ToolState::Pending { .. } | ToolState::Running { .. } => return Vec::new(),
        };
        if !self.tools.insert(part.clone()) {
            return Vec::new();
        }
        let tool_call_id = AiToolCallId::new(call_id.as_str());
        let now = Utc::now();
        vec![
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
        ]
    }
}
