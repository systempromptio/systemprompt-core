//! What the phone keeps of a paired desktop, and the events that change it.
//!
//! The desktop sends its engine's own records (`systemprompt_models::session`
//! sessions, messages and parts) plus what the store does not hold: whether a
//! session runs, where a turn ended, a step waiting to retry, what finished
//! background work reported, and the permission and question requests. The
//! state is plain data; [`PairedModel::apply`] is the only writer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::engine::{PermissionId, QuestionId};
use systemprompt_models::session::{
    CallId, Message, MessageError, MessageId, MessageWithParts, Part, PartId, Session, SessionId,
};

/// How a turn ended on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairedOutcome {
    Succeeded,
    Failed,
    Interrupted,
}

/// What finished background work names: a child session or a shell job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PairedReportSource {
    Subagent { session_id: SessionId },
    Shell { shell_id: String },
}

/// How finished background work said it ended, kept as sent when unknown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairedReportState {
    Completed,
    #[serde(untagged)]
    Other(String),
}

/// A permission request the engine put to the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedPermission {
    pub id: PermissionId,
    pub session_id: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<CallId>,
    pub action: String,
    #[serde(default)]
    pub resources: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// How a permission request was answered; `Closed` when it went away
/// unanswered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PairedReply {
    Once,
    Always,
    Reject,
    Closed,
}

/// A question form the engine opened for a question tool call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedAsk {
    pub id: QuestionId,
    pub session_id: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<CallId>,
}

/// How a question form was settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairedSettle {
    Answered,
    Cancelled,
}

/// One change the desktop sends; the phone applies them in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PairedEvent {
    Reset,
    DesktopNamed {
        name: String,
    },
    SessionUpdated {
        session: Box<Session>,
    },
    SessionRemoved {
        session_id: SessionId,
    },
    MessageUpdated {
        message: Message,
    },
    MessageRemoved {
        session_id: SessionId,
        message_id: MessageId,
    },
    PartUpdated {
        part: Box<Part>,
    },
    PartDelta {
        session_id: SessionId,
        message_id: MessageId,
        part_id: PartId,
        delta: String,
    },
    Status {
        session_id: SessionId,
        running: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        outcome: Option<PairedOutcome>,
    },
    TurnEnded {
        session_id: SessionId,
        after: Option<MessageId>,
        at: i64,
        outcome: PairedOutcome,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<MessageError>,
    },
    Retrying {
        session_id: SessionId,
        message_id: MessageId,
        attempt: u32,
        at: i64,
        message: String,
    },
    Reported {
        session_id: SessionId,
        after: Option<MessageId>,
        at: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<PairedReportSource>,
        state: PairedReportState,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        description: Option<String>,
    },
    PermissionAsked {
        permission: PairedPermission,
    },
    PermissionReplied {
        id: PermissionId,
        reply: PairedReply,
    },
    QuestionAsked {
        question: PairedAsk,
    },
    QuestionSettled {
        id: QuestionId,
        state: PairedSettle,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mark {
    pub(crate) after: Option<MessageId>,
    pub(crate) at: i64,
    pub(crate) kind: MarkKind,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MarkKind {
    End {
        outcome: PairedOutcome,
        error: Option<MessageError>,
    },
    Report {
        source: Option<PairedReportSource>,
        state: PairedReportState,
        text: String,
        description: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Retry {
    pub(crate) message_id: MessageId,
    pub(crate) attempt: u32,
    pub(crate) at: i64,
    pub(crate) message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SessionRecord {
    pub(crate) session: Session,
    pub(crate) messages: Vec<MessageWithParts>,
    pub(crate) orphans: Vec<Part>,
    pub(crate) marks: Vec<Mark>,
    pub(crate) retries: Vec<Retry>,
    pub(crate) running: bool,
    pub(crate) outcome: Option<PairedOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PermissionRecord {
    pub(crate) ask: PairedPermission,
    pub(crate) reply: Option<PairedReply>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuestionRecord {
    pub(crate) ask: PairedAsk,
    pub(crate) settled: Option<PairedSettle>,
}

/// The phone's model of one paired desktop.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PairedModel {
    pub(crate) desktop: String,
    pub(crate) sessions: Vec<SessionRecord>,
    pub(crate) permissions: Vec<PermissionRecord>,
    pub(crate) questions: Vec<QuestionRecord>,
    pub(crate) early_replies: Vec<(PermissionId, PairedReply)>,
    pub(crate) early_settles: Vec<(QuestionId, PairedSettle)>,
}

impl PairedModel {
    #[must_use]
    pub fn named(desktop: impl Into<String>) -> Self {
        Self {
            desktop: desktop.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn desktop(&self) -> &str {
        &self.desktop
    }

    pub(crate) fn record(&self, id: &SessionId) -> Option<&SessionRecord> {
        self.sessions.iter().find(|record| &record.session.id == id)
    }

    pub(crate) fn record_mut(&mut self, id: &SessionId) -> Option<&mut SessionRecord> {
        self.sessions
            .iter_mut()
            .find(|record| &record.session.id == id)
    }
}
