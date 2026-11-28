//! [`SessionsError`]: every failure of the session record and approvals.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::NotificationSinkError;
use systemprompt_identifiers::{CallId, ContextId};
use systemprompt_models::api::KeysetCursorError;
use systemprompt_models::notifications::NotificationKindError;
use systemprompt_traits::RepositoryError;
use thiserror::Error;

use super::runtime::SessionRuntimeError;

#[derive(Debug, Error)]
pub enum SessionsError {
    /// No session with this id is the caller's. A session another user owns
    /// is reported the same way, so its existence is not disclosed.
    #[error("session {0} not found")]
    SessionNotFound(ContextId),

    /// No held call with this id belongs to any session.
    #[error("approval {0} not found")]
    ApprovalNotFound(CallId),

    /// The held call belongs to a session another user owns.
    #[error("approval {0} belongs to a session the caller does not own")]
    NotOwner(CallId),

    /// The instance writes only the log of a session it runs; a device
    /// reports its own session's log.
    #[error("session {0} is reported by a device; the instance does not write its log")]
    DeviceReported(ContextId),

    /// An append named a position already holding a different event.
    #[error("session {context_id} already holds a different event at seq {seq}")]
    SeqConflict { context_id: ContextId, seq: u64 },

    #[error("no remote runtime takes control of session {0} on this node")]
    RuntimeUnavailable(ContextId),

    #[error("the remote runtime did not take the command: {0}")]
    Runtime(#[from] SessionRuntimeError),

    #[error("session cursor {position} is beyond any session log")]
    CursorOutOfRange { position: u64 },

    #[error("session list cursor is malformed: {0}")]
    MalformedCursor(#[source] KeysetCursorError),

    #[error("session list filter {key} is invalid: {source}")]
    FilterValue {
        key: String,
        #[source]
        source: serde::de::value::Error,
    },

    #[error("session list limit {raw:?} is not a count")]
    FilterLimit { raw: String },

    #[error("session list filter names unknown field {field:?}")]
    UnknownFilter { field: String },

    #[error("stored session value is invalid: {column} = {value:?}")]
    Corrupt { column: &'static str, value: String },

    #[error("approval {0} stayed pending after a decision matched nothing")]
    UndecidedApproval(CallId),

    #[error("decider lookup failed: {0}")]
    Decider(#[source] systemprompt_users::UserError),

    #[error("notification kind: {0}")]
    NotificationKind(#[from] NotificationKindError),

    #[error("notification sink: {0}")]
    Notification(#[from] NotificationSinkError),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("repository error: {0}")]
    Repository(#[from] RepositoryError),
}

impl From<sqlx::Error> for SessionsError {
    fn from(error: sqlx::Error) -> Self {
        Self::Repository(RepositoryError::from(error))
    }
}

pub type SessionsResult<T> = Result<T, SessionsError>;
