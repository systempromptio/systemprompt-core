//! The session projection of a headless run: the event stream of the
//! `remote` role, written as [`RemoteRoleLine`]s the instance records.
//!
//! The store writes an assistant text part whole when it is created and then
//! streams each later piece as a delta carrying the length the text reached,
//! so text is projected as a start the first time an assistant text part is
//! seen, one content delta per piece of text not yet sent (a delta or a whole
//! read of the part covering text already sent yields only the rest), and an
//! end when its step finishes or the session goes idle. After a lag on the
//! store's feed the session's messages are read again: every assistant text
//! part not yet ended is projected from the text already sent, including a
//! part created since the projection opened whose creation and message the
//! lag both dropped, so each such part is opened and its text sent once.
//! A tool part is projected once, when it has completed or failed: start,
//! arguments, end and result together. A permission request becomes a held
//! call the instance asks the owner about; the run's end becomes the
//! `finished` line. Questions and their answers, permission replies, the
//! todo list, reasoning, each tool's output or error, each step's end with
//! its finish reason, usage and model, the child session a sub-task
//! started, artifacts and the
//! requests a chat tool puts on the desk are projected as typed
//! [`SessionCustomEvent`]s, so a phone sees what the window sees. Each
//! artifact version is projected once from its part and once from the
//! store's write, which carries its body within the payload's cap.
//! Once the run's `started` line names its session, the events of any other
//! session (a child a sub-task started) are projected apart, one projection
//! per child, and written as `child` lines naming it, so the session's own
//! lines never carry a child's text, tools or idle status.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod calls;
mod children;
mod parts;
mod steps;

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use systemprompt_engine::run::{Reply, RunStatus};
use systemprompt_engine::store::{PartId, SessionId};
use systemprompt_identifiers::engine::now_ms;
use systemprompt_identifiers::{ArtifactId, CallId, MessageId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload, GenericCustomPayload, RunErrorPayload};
use systemprompt_models::session::Role;
use systemprompt_models::sessions::{
    DeskRequestedPayload, DeskWithdrawnPayload, PermissionRepliedPayload, QuestionAnsweredPayload,
    QuestionAskedPayload, RemoteReply, RemoteRoleLine, RemoteRoleOutcome, SessionCustomEvent,
    TodosUpdatedPayload,
};

use crate::command::event::RunEvent;
use crate::command::exit::ExitStatus;

/// What the projection remembers between lines.
///
/// When it opened (a part created since then belongs to this run), each
/// message's role, each open text part and how many bytes of it were
/// sent (always a character boundary, so a delta or a part read again from
/// the store after a lag yields exactly the text not yet sent), the text
/// parts already ended (a later write or delta of one is not projected
/// again, so text is never projected twice), and the tool parts already
/// projected, the model of each assistant message, the step-finish parts
/// already projected and the parts whose sub-task start was projected.
/// `root` is the session the run started, once its `started` line is seen;
/// each other session's events are projected apart in `children`.
#[derive(Debug)]
pub struct SessionProjection {
    opened_at: i64,
    roles: HashMap<systemprompt_identifiers::engine::MessageId, Role>,
    open: HashMap<PartId, usize>,
    ended: HashSet<PartId>,
    tools: HashSet<PartId>,
    reasoning: HashMap<PartId, usize>,
    artifacts: HashSet<(ArtifactId, u32)>,
    bodies: HashSet<(ArtifactId, u32)>,
    models: HashMap<systemprompt_identifiers::engine::MessageId, String>,
    finished: HashSet<PartId>,
    subtasks: HashSet<PartId>,
    root: Option<SessionId>,
    children: HashMap<SessionId, Self>,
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

fn typed(run: &RunEvent) -> Vec<RemoteRoleLine> {
    match run {
        RunEvent::Todos { todos, .. } => match serde_json::to_value(todos) {
            Ok(todos) => custom(&SessionCustomEvent::TodosUpdated(TodosUpdatedPayload {
                todos,
            })),
            Err(error) => {
                tracing::warn!(%error, "a todo list could not be encoded");
                Vec::new()
            },
        },
        RunEvent::QuestionAsked { ask } => match serde_json::to_value(&ask.questions) {
            Ok(questions) => custom(&SessionCustomEvent::QuestionAsked(QuestionAskedPayload {
                question_id: ask.id.clone(),
                questions,
            })),
            Err(error) => {
                tracing::warn!(question = %ask.id, %error, "a question request could not be encoded");
                Vec::new()
            },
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
        _ => Vec::new(),
    }
}

impl Default for SessionProjection {
    fn default() -> Self {
        Self {
            opened_at: now_ms(),
            roles: HashMap::new(),
            open: HashMap::new(),
            ended: HashSet::new(),
            tools: HashSet::new(),
            reasoning: HashMap::new(),
            artifacts: HashSet::new(),
            bodies: HashSet::new(),
            models: HashMap::new(),
            finished: HashSet::new(),
            subtasks: HashSet::new(),
            root: None,
            children: HashMap::new(),
        }
    }
}

impl SessionProjection {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn project(&mut self, run: &RunEvent) -> Vec<RemoteRoleLine> {
        if let Some(lines) = self.routed(run) {
            return lines;
        }
        match run {
            RunEvent::Started { session_id, .. } => {
                self.root = Some(session_id.clone());
                Vec::new()
            },
            RunEvent::Message { message } => {
                self.remember(message);
                Vec::new()
            },
            RunEvent::Part { part } => self.part(part),
            RunEvent::Artifact { artifact } => self.artifact(artifact),
            RunEvent::PartDelta {
                part_id,
                delta,
                len,
                ..
            } => self.delta(part_id, delta, *len),
            RunEvent::PermissionAsked { ask } => vec![RemoteRoleLine::ApprovalAsked {
                call_id: CallId::new(ask.call_id.as_str()),
                permission_id: ask.id.clone(),
                tool: ask.tool.clone(),
                title: ask.title.clone(),
                input: ask.input.clone(),
                target: ask.target.clone(),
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
            RunEvent::Todos { .. }
            | RunEvent::QuestionAsked { .. }
            | RunEvent::QuestionAnswered { .. }
            | RunEvent::PermissionReplied { .. }
            | RunEvent::DeskRequested { .. }
            | RunEvent::DeskWithdrawn { .. } => typed(run),
            RunEvent::Session { .. }
            | RunEvent::Status { .. }
            | RunEvent::MessageRemoved { .. }
            | RunEvent::PartRemoved { .. }
            | RunEvent::Lagged { .. }
            | RunEvent::Relaunched { .. } => Vec::new(),
        }
    }
}
