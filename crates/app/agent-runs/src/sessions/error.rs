//! [`SessionsError`]: every failure of the session record and approvals.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::NotificationSinkError;
use systemprompt_identifiers::{CallId, ContextId, MessageId};
use systemprompt_models::api::KeysetCursorError;
use systemprompt_models::notifications::NotificationKindError;
use systemprompt_traits::RepositoryError;
use thiserror::Error;

use super::runtime::SessionRuntimeError;

pub const MAX_SESSION_TITLE_LEN: usize = 200;

/// Every failure of the session record and approvals.
///
/// A session another user owns is reported as `SessionNotFound` and a held
/// call of another user's session as `ApprovalNotFound`, so neither's
/// existence is disclosed.
#[derive(Debug, Error)]
pub enum SessionsError {
    #[error("session {0} not found")]
    SessionNotFound(ContextId),

    #[error("owner message {0} is already recorded in its session")]
    MessageHeld(MessageId),

    #[error("a session title is 1 to {MAX_SESSION_TITLE_LEN} characters")]
    InvalidTitle,

    #[error("session {0} is live; cancel it before deleting it")]
    SessionLive(ContextId),

    #[error("approval {0} not found")]
    ApprovalNotFound(CallId),

    #[error("approval {0} is already held by another session")]
    ApprovalHeldElsewhere(CallId),

    #[error("an allow of the held call {call_id} is refused: {refusal}")]
    ApprovalPolicyDenied {
        call_id: CallId,
        refusal: PolicyRefusal,
    },

    #[error(
        "this host holds no decision seal key, so the allow of the held call {0} was not recorded"
    )]
    DecisionSealUnavailable(CallId),

    #[error("an allow of the held call {0} names other input than the call holds")]
    ApprovalInputChanged(CallId),

    #[error("held call {0} is allowed once only; no allow for the session is offered")]
    SessionAllowUnavailable(CallId),

    #[error(
        "a device may not publish the reserved event {name:?} for a call its session does not hold"
    )]
    ReservedEvent { name: String },

    #[error("session {0} is reported by a device; the instance does not write its log")]
    DeviceReported(ContextId),

    #[error("this instance does not admit sessions published by a device")]
    PublishNotAdmitted,

    #[error("session {0} is a sub-task's child session; it is steered through its parent")]
    ChildSession(ContextId),

    #[error("session {0} has ended; the instance takes no more of its log")]
    PublishEnded(ContextId),

    #[error("an upload to session {context_id} would leave a gap after cursor {acknowledged:?}")]
    PublishGap {
        context_id: ContextId,
        acknowledged: Option<u64>,
    },

    #[error(
        "a device session's first event must be its session_opened event naming that device, a local mode and an agent: {0}"
    )]
    PublishUnopened(ContextId),

    #[error("session {context_id} holds more than {cap} engine changes since its latest baseline")]
    EngineChangesOverCap { context_id: ContextId, cap: usize },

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

    #[error("approval default lookup failed: {0}")]
    ApprovalDefault(#[source] systemprompt_users::UserError),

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

/// Why an allow of a held call is refused before it is recorded.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PolicyRefusal {
    #[error("governance denies it: {reason}")]
    Denied { reason: String },
}

pub type SessionsResult<T> = Result<T, SessionsError>;
