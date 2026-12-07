//! Approval request types and argument-digest helpers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{
    CallId, ContextId, McpServerId, McpToolName, SessionId, TraceId, UserId,
};
use systemprompt_models::sessions::HeldTarget;

pub const DECISION_MARKER: &str = "approval_decider";

/// A held call a timeout sweep marked `expired`, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpiredApproval {
    pub call_id: CallId,
    pub decided_at: DateTime<Utc>,
}

/// Lifecycle of a held call. Bound to the `approval_requests.status` column,
/// which carries a matching SQL CHECK (widened by migration 030).
///
/// A decision moves a row out of `Pending` exactly once: it is written with
/// `UPDATE ... WHERE status = 'pending'`, so the first decision wins in the
/// database and a later one updates nothing
/// ([`ApprovalRepository::record_decision_in`] returns `None`).
///
/// [`ApprovalRepository::record_decision_in`]: super::ApprovalRepository::record_decision_in
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, sqlx::Type)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    AllowedForSession,
    Denied,
    Expired,
}

impl ApprovalStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::AllowedForSession => "allowed_for_session",
            Self::Denied => "denied",
            Self::Expired => "expired",
        }
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pending" => Some(Self::Pending),
            "approved" => Some(Self::Approved),
            "allowed_for_session" => Some(Self::AllowedForSession),
            "denied" => Some(Self::Denied),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_resolved(self) -> bool {
        !matches!(self, Self::Pending)
    }

    #[must_use]
    pub const fn allows(self) -> bool {
        matches!(self, Self::Approved | Self::AllowedForSession)
    }
}

impl std::fmt::Display for ApprovalStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A held call, as the console renders it and the waiter reads it back.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ApprovalRequest {
    pub call_id: CallId,
    pub tool_name: McpToolName,
    pub server_name: McpServerId,
    // JSON: the tool arguments verbatim, so the approver authorises exactly
    // what will run rather than a re-rendered summary of it.
    pub arguments: serde_json::Value,
    pub args_digest: String,
    pub requested_by: UserId,
    pub session_id: Option<SessionId>,
    pub trace_id: Option<TraceId>,
    pub rule: String,
    pub status: ApprovalStatus,
    pub approver_id: Option<UserId>,
    pub approver_username: Option<String>,
    pub decided_at: Option<DateTime<Utc>>,
    pub decision_note: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_id: Option<ContextId>,
}

/// Which held calls a queue read covers. A `pending` row past its
/// `expires_at` is nobody's to answer any more, so it reads as lapsed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ApprovalListFilter {
    #[default]
    All,
    Live,
    Lapsed,
    Status(ApprovalStatus),
}

impl ApprovalListFilter {
    #[must_use]
    pub const fn as_param(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Live => Some("pending"),
            Self::Lapsed => Some("expired"),
            Self::Status(status) => Some(status.as_str()),
        }
    }
}

/// The queue's counts; a lapsed `pending` row counts as expired.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ApprovalStats {
    pub pending: i64,
    pub approved: i64,
    pub denied: i64,
    pub expired: i64,
    pub oldest_pending_at: Option<DateTime<Utc>>,
}

/// What the enforcement point knows when it parks a call. `target` is the
/// managed MCP server and tool a remote role's held call would run.
#[derive(Debug, Clone)]
pub struct NewApprovalRequest<'a> {
    pub call_id: &'a CallId,
    pub tool_name: &'a McpToolName,
    pub server_name: &'a McpServerId,
    pub target: Option<&'a HeldTarget>,
    // JSON: MCP tool-call arguments are the tool's own JSON object.
    pub arguments: &'a serde_json::Value,
    pub requested_by: &'a UserId,
    pub session_id: Option<&'a SessionId>,
    pub trace_id: Option<&'a TraceId>,
    pub rule: &'a str,
    pub expires_in_seconds: u64,
}

/// One human's answer to a held call, as the approval decider records it.
///
/// Grouped rather than passed loose because the fields are only ever
/// meaningful together: a status without an approver is not a decision. An
/// allow carries the end of the window it admits in and the decider's seal;
/// a deny carries neither.
#[derive(Debug, Clone, Copy)]
pub struct ApprovalVerdict<'a> {
    pub status: ApprovalStatus,
    pub approver_id: &'a UserId,
    pub approver_username: &'a str,
    pub note: Option<&'a str>,
    pub decided_at: DateTime<Utc>,
    pub admits: Option<SealedAllow<'a>>,
}

/// The window and seal an allow is recorded with.
#[derive(Debug, Clone, Copy)]
pub struct SealedAllow<'a> {
    pub admits_until: DateTime<Utc>,
    pub seal: &'a str,
}

/// The decision columns of a held call, as a spend reads them back before it
/// verifies the seal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionRecord {
    pub requested_by: UserId,
    pub approver_id: Option<UserId>,
    pub decided_at: Option<DateTime<Utc>>,
    pub admits_until: Option<DateTime<Utc>>,
    pub marker: Option<String>,
    pub seal: Option<String>,
}

impl DecisionRecord {
    #[must_use]
    pub fn by_decider(&self) -> bool {
        self.marker.as_deref() == Some(DECISION_MARKER)
    }

    #[must_use]
    pub fn by_requester(&self) -> bool {
        self.approver_id.as_ref() == Some(&self.requested_by)
    }

    #[must_use]
    pub fn admits_at(&self, now: DateTime<Utc>) -> bool {
        self.admits_until.is_some_and(|until| until > now)
    }
}

/// The sealed columns a spend verified, compared again by the spend's
/// `UPDATE` so a row edited after the read is not spent.
#[derive(Debug, Clone, Copy)]
pub struct VerifiedAllow<'a> {
    pub status: ApprovalStatus,
    pub decided_at: DateTime<Utc>,
    pub admits_until: DateTime<Utc>,
    pub seal: &'a str,
}

/// The single spend of an allowed held call.
///
/// The session it is recorded for (none for a held call of a caller with no
/// session), its requester, the managed MCP server and tool it was held for,
/// the digest of the input the owner was shown and the sealed decision the
/// spender verified.
#[derive(Debug, Clone, Copy)]
pub struct HeldSpend<'a> {
    pub call_id: &'a CallId,
    pub context_id: Option<&'a ContextId>,
    pub requested_by: &'a UserId,
    pub server: &'a McpServerId,
    pub tool: &'a McpToolName,
    pub args_digest: &'a str,
    pub allow: VerifiedAllow<'a>,
}

/// The newest held call of a caller with no session for one server, tool and
/// input that can still be answered or spent.
#[derive(Debug, Clone, Copy)]
pub struct OpenHold<'a> {
    pub requested_by: &'a UserId,
    pub server: &'a McpServerId,
    pub tool: &'a McpToolName,
    pub args_digest: &'a str,
}

#[must_use]
// JSON: MCP tool-call arguments, canonicalised and hashed to bind an approval.
pub fn args_digest(arguments: &serde_json::Value) -> String {
    systemprompt_models::sessions::input_hash(arguments)
}
