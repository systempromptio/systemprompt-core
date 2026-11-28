//! Approvals as a phone, the web and the desktop see them: the held call, the
//! decision, and the outcome the instance recorded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{AgentName, CallId, ContextId, UserId};

use super::widen::PolicyWidening;

/// A held call as its owner sees it, from `GET`
/// [`crate::ApiPaths::APPROVALS`] or [`crate::ApiPaths::APPROVAL_ROUTE`].
///
/// Only the owner of the session is shown it. `summary` is the server's
/// redaction of the input, by the same rules as audit views; the raw
/// arguments never leave the instance on this route. The instance's own
/// verdict ran before a person was asked, so what is offered here is only
/// what policy left to a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalView {
    pub call_id: CallId,
    pub context_id: ContextId,
    pub agent: AgentName,
    pub tool: String,
    pub summary: String,
    /// Present when the held call is a request to widen the sandbox policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widening: Option<PolicyWidening>,
    pub requested_at: DateTime<Utc>,
    /// After this instant the request is denied, never allowed.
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
    /// "Always allow this tool for this run": recorded on the session and
    /// applying to it alone.
    AllowForSession,
    /// Deny; `feedback` is returned to the agent.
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
    /// True only for the two allowing outcomes. `TimedOut` denies.
    #[must_use]
    pub const fn allows(&self) -> bool {
        matches!(self, Self::Allowed | Self::AllowedForSession)
    }
}

/// Whether the caller's decision is the one recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionRecording {
    /// This call recorded the decision.
    Recorded,
    /// An earlier decision was recorded; this call changed nothing.
    AlreadyDecided,
    /// The request had timed out and was denied; this call changed nothing.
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
    /// Absent for `TimedOut`: no person decided.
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
