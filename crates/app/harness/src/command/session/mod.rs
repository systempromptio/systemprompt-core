//! The session projection of a headless run: the event stream of the
//! `remote` role, written as [`RemoteRoleLine`]s the instance records.
//!
//! The store writes a part each time it grows, so text is projected as a
//! start the first time an assistant text part is seen, one content delta
//! per growth, and an end when its step finishes or the session goes idle.
//! A tool part is projected once, when it has completed or failed: start,
//! arguments, end and result together. A permission request becomes a held
//! call the instance asks the owner about; the run's end becomes the
//! `finished` line. Questions and their answers, permission replies, the
//! todo list, reasoning, each tool's output or error, artifacts and the
//! requests a chat tool puts on the desk are projected as typed
//! [`SessionCustomEvent`]s, so a phone sees what the window sees.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use systemprompt_engine::run::{Reply, RunStatus};
use systemprompt_engine::store::{CallId as EngineCallId, PartId};
use systemprompt_identifiers::{AiToolCallId, CallId, MessageId};
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, MessageRole, RunErrorPayload,
    TextMessageContentPayload, TextMessageEndPayload, TextMessageStartPayload, ToolCallArgsPayload,
    ToolCallEndPayload, ToolCallResultPayload, ToolCallStartPayload,
};
use systemprompt_models::session::{Part, PartBody, Role, ToolState};
use systemprompt_models::sessions::{
    ArtifactUpdatedPayload, DeskRequestedPayload, DeskWithdrawnPayload, PermissionRepliedPayload,
    QuestionAnsweredPayload, QuestionAskedPayload, ReasoningPayload, RemoteReply, RemoteRoleLine,
    RemoteRoleOutcome, SessionCustomEvent, TodosUpdatedPayload, ToolOutputPayload,
};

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
    reasoning: HashMap<PartId, usize>,
    artifacts: HashSet<(String, u32)>,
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

fn custom(custom: &SessionCustomEvent) -> Vec<RemoteRoleLine> {
    let payload =
        serde_json::to_value(custom).and_then(serde_json::from_value::<GenericCustomPayload>);
    match payload {
        Ok(payload) => vec![event(AgUiEvent::Custom {
            timestamp: Utc::now(),
            payload: Box::new(CustomPayload::Generic(payload)),
        })],
        Err(error) => {
            tracing::warn!(%error, "a session custom event could not be encoded");
            Vec::new()
        },
    }
}

fn remote_reply(reply: &Reply) -> RemoteReply {
    match reply {
        Reply::Once => RemoteReply::Once,
        Reply::Always => RemoteReply::Always,
        Reply::Reject { feedback } => RemoteReply::Reject {
            feedback: feedback.clone(),
        },
    }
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
            RunEvent::Todos { todos, .. } => {
                custom(&SessionCustomEvent::TodosUpdated(TodosUpdatedPayload {
                    todos: serde_json::to_value(todos).unwrap_or_default(),
                }))
            },
            RunEvent::QuestionAsked { ask } => {
                custom(&SessionCustomEvent::QuestionAsked(QuestionAskedPayload {
                    question_id: ask.id.clone(),
                    questions: serde_json::to_value(&ask.questions).unwrap_or_default(),
                }))
            },
            RunEvent::QuestionAnswered { id, answers, .. } => custom(
                &SessionCustomEvent::QuestionAnswered(QuestionAnsweredPayload {
                    question_id: id.clone(),
                    answers: answers.clone(),
                }),
            ),
            RunEvent::PermissionReplied { id, reply, .. } => custom(
                &SessionCustomEvent::PermissionReplied(PermissionRepliedPayload {
                    permission_id: id.clone(),
                    reply: remote_reply(reply),
                }),
            ),
            RunEvent::DeskRequested { request } => match serde_json::to_value(request) {
                Ok(value) => custom(&SessionCustomEvent::DeskRequested(DeskRequestedPayload {
                    request_id: request.id.as_str().to_owned(),
                    request: value,
                })),
                Err(error) => {
                    tracing::warn!(%error, "a desk request could not be encoded");
                    Vec::new()
                },
            },
            RunEvent::DeskWithdrawn { id } => {
                custom(&SessionCustomEvent::DeskWithdrawn(DeskWithdrawnPayload {
                    request_id: id.as_str().to_owned(),
                }))
            },
            RunEvent::Started { .. }
            | RunEvent::Session { .. }
            | RunEvent::Status { .. }
            | RunEvent::MessageRemoved { .. }
            | RunEvent::PartRemoved { .. }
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
            PartBody::Reasoning { text, .. } => self.reasoning(&part.id, text),
            PartBody::Artifact {
                artifact_id,
                kind,
                title,
                version,
            } => {
                if !self
                    .artifacts
                    .insert((artifact_id.as_str().to_owned(), *version))
                {
                    return Vec::new();
                }
                custom(&SessionCustomEvent::ArtifactUpdated(
                    ArtifactUpdatedPayload {
                        artifact_id: artifact_id.clone(),
                        kind: serde_json::to_value(kind)
                            .ok()
                            .and_then(|kind| kind.as_str().map(str::to_owned))
                            .unwrap_or_default(),
                        title: title.clone(),
                        version: *version,
                    },
                ))
            },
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

    fn reasoning(&mut self, part: &PartId, text: &str) -> Vec<RemoteRoleLine> {
        let sent = self.reasoning.get(part).copied().unwrap_or(0);
        if text.is_empty() || text.len() <= sent {
            return Vec::new();
        }
        self.reasoning.insert(part.clone(), text.len());
        custom(&SessionCustomEvent::Reasoning(ReasoningPayload {
            part_id: part.as_str().to_owned(),
            text: text.to_owned(),
        }))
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
        let (input, result, failed) = match state {
            ToolState::Completed { input, output, .. } => (input, output, false),
            ToolState::Error { input, error, .. } => (input, error, true),
            ToolState::Pending { .. } | ToolState::Running { .. } => return Vec::new(),
        };
        if !self.tools.insert(part.clone()) {
            return Vec::new();
        }
        let tool_call_id = AiToolCallId::new(call_id.as_str());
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
        lines
    }
}
