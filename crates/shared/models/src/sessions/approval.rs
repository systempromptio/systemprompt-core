//! Approvals as a phone, the web and the desktop see them: the held call, the
//! decision, and the outcome the instance recorded.
//!
//! An `Allow` or an `AllowForSession` is checked against governance at
//! decision time; one it refuses is answered `403` with the
//! [`APPROVAL_POLICY_DENIED`] `error_key`. A `Deny` is never refused this way.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{AgentName, CallId, ContextId, UserId};

use super::mode::ExecutionMode;
use super::record::SessionProvenance;
use super::widen::PolicyWidening;

pub const APPROVAL_POLICY_DENIED: &str = "approval_policy_denied";

/// A held call as its owner sees it, from `GET`
/// [`crate::ApiPaths::APPROVALS`] or [`crate::ApiPaths::APPROVAL_ROUTE`].
///
/// Only the owner of the session is shown it. `summary` is the server's
/// redaction of the input, by the same rules as audit views
/// (`systemprompt_logging::sanitize`); the raw arguments never leave the
/// instance on this route. `mode` and `provenance` are the session's, so the
/// decider sees whether the call would run on a machine and whether the
/// instance witnessed the session or a device reported it. The instance's own
/// verdict ran before a person was asked, so what is offered here is only
/// what policy left to a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalView {
    pub call_id: CallId,
    pub context_id: ContextId,
    pub agent: AgentName,
    pub mode: ExecutionMode,
    pub provenance: SessionProvenance,
    pub tool: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widening: Option<PolicyWidening>,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// The caller's pending approvals, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingApprovals {
    pub approvals: Vec<ApprovalView>,
}

/// A person's answer to a held call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApprovalDecision {
    Allow,
    AllowForSession,
    Deny {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feedback: Option<String>,
    },
}

/// `POST` [`crate::ApiPaths::APPROVAL_DECISION_ROUTE`]. One idempotent call:
/// a client that lost its connection resends it and reads the recorded
/// outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalDecisionRequest {
    pub decision: ApprovalDecision,
}

/// What became of a held call. A request no one answered in time is
/// `TimedOut`, which denies: there is no outcome that allows by default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ApprovalOutcome {
    Allowed,
    AllowedForSession,
    Denied {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        feedback: Option<String>,
    },
    TimedOut,
}

impl ApprovalOutcome {
    #[must_use]
    pub const fn allows(&self) -> bool {
        matches!(self, Self::Allowed | Self::AllowedForSession)
    }
}

/// Whether the caller's decision is the one recorded.
///
/// The approval store records a decision with one
/// `UPDATE approval_requests SET status = .., approver_id = .., decided_at =
/// NOW() WHERE call_id = $1 AND status = 'pending' AND expires_at > NOW()`. The
/// database, not the handler, decides which decision wins: the first update
/// matches the row and is `Recorded`; every later one matches nothing and
/// reads back the row as `AlreadyDecided` or `Expired`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionRecording {
    Recorded,
    AlreadyDecided,
    Expired,
}

/// The answer to a decision: always the outcome the instance holds, which is
/// the caller's own only when `recording` is `Recorded`. The first decision
/// wins and a later one cannot overturn it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalDecisionResponse {
    pub call_id: CallId,
    pub recording: DecisionRecording,
    pub outcome: ApprovalOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<UserId>,
    pub decided_at: DateTime<Utc>,
}

/// The `approval_requested` custom event: a call is held for its owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalRequestedPayload {
    pub approval: ApprovalView,
}

/// The `approval_decided` custom event: the recorded outcome, so every
/// client updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalDecidedPayload {
    pub call_id: CallId,
    pub outcome: ApprovalOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<UserId>,
    pub decided_at: DateTime<Utc>,
}
