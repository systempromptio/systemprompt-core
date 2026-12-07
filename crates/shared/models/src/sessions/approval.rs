//! Approvals as a phone, the web and the desktop see them: the held call, the
//! decision, and the outcome the instance recorded.
//!
//! An `Allow` or an `AllowForSession` is checked against governance at
//! decision time; one it refuses is answered `403` with the
//! [`APPROVAL_POLICY_DENIED`] `error_key`. A `Deny` is never refused this way.
//! An `AllowForSession` of a held call whose view does not offer it
//! (`session_allow` is false: a remote role's Drive write) is answered `422`
//! with the [`SESSION_ALLOW_UNAVAILABLE`] `error_key` and records nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use systemprompt_identifiers::{AgentName, CallId, ContextId, UserId};

use super::mode::ExecutionMode;
use super::record::SessionProvenance;
use super::role::HeldTarget;
use super::settings_proposal::{SettingsApplied, SettingsProposal};
use super::widen::PolicyWidening;

pub const APPROVAL_POLICY_DENIED: &str = "approval_policy_denied";
pub const SESSION_ALLOW_UNAVAILABLE: &str = "session_allow_unavailable";

/// A held call as its owner sees it, from `GET`
/// [`crate::ApiPaths::APPROVALS`] or [`crate::ApiPaths::APPROVAL_ROUTE`].
///
/// Only the held call's requester (the owner of its session, or for a held
/// call no session holds, the user whose call was held) is shown it.
/// `summary` is the server's redaction of the input, by the same rules as audit
/// views (`systemprompt_logging::sanitize`); the raw arguments never leave the
/// instance on this route, except a settings proposal's (`proposal`). `session`
/// is the session that holds the call, absent for a call no session holds; on
/// the wire its fields sit beside the view's own and are omitted together. The
/// instance's own verdict ran before a person was asked, so what is offered
/// here is only what policy left to a person. `rule` names the governance rule
/// that held the call, when the instance recorded one. `target` names the
/// managed MCP server and the tool, as two fields, when the held call is a
/// remote role's call to one; `tool` is then the governed name the policy
/// evaluates. `session_allow` says whether an allow for the session is offered:
/// it is false for a remote role's Drive write, which is allowed once only, and
/// for a sandbox widening asked in a `Remote` session or by a call no session
/// holds, whose allow for the session is recorded as a single allow.
/// `proposal` is the settings proposal exactly as the agent recorded it, so
/// its owner can confirm what would change: present only for a call held
/// under the settings proposal rule whose tool is `propose_settings_change`
/// and whose recorded arguments still read as a valid proposal, omitted
/// otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalView {
    pub call_id: CallId,
    #[serde(flatten)]
    pub session: Option<ApprovalSession>,
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<HeldTarget>,
    pub summary: String,
    #[serde(default)]
    pub input_hash: String,
    #[serde(default)]
    pub session_allow: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widening: Option<PolicyWidening>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal: Option<SettingsProposal>,
    pub requested_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// The session that holds a held call, as its owner is shown it.
///
/// `mode` and `provenance` are the session's, so the decider sees whether the
/// call would run on a machine and whether the instance witnessed the session
/// or a device reported it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalSession {
    pub context_id: ContextId,
    pub agent: AgentName,
    pub mode: ExecutionMode,
    pub provenance: SessionProvenance,
}

#[must_use]
// JSON: a tool call's input, hashed with its object keys sorted so the same
// input hashes alike however it was serialised; equal to governance's
// `args_digest` of the same value.
pub fn input_hash(input: &Value) -> String {
    let digest = Sha256::digest(canonical_input(input).as_bytes());
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in &digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

// JSON: the same tool input as `input_hash`, walked to its key-sorted form.
fn canonical_input(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let inner = keys
                .into_iter()
                .map(|key| {
                    format!(
                        "{}:{}",
                        serde_json::to_string(key).unwrap_or_default(),
                        canonical_input(&map[key])
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{inner}}}")
        },
        Value::Array(items) => {
            let inner = items
                .iter()
                .map(canonical_input)
                .collect::<Vec<_>>()
                .join(",");
            format!("[{inner}]")
        },
        other => other.to_string(),
    }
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
///
/// `input_hash` is the [`ApprovalView::input_hash`] the decider was shown.
/// When it is sent, an allow is refused unless it names the held call's
/// input; a client that sends none is bound to the held input all the same:
/// the held call's input is never rewritten, and the allow admits only a call
/// whose input has that hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalDecisionRequest {
    pub decision: ApprovalDecision,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_hash: Option<String>,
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
/// The approval decider records a decision with one conditional update of the
/// held call that matches only while it is pending and inside its deadline. The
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

/// The answer to a decision: always the outcome the instance holds.
///
/// It is the caller's own only when `recording` is `Recorded`. The first
/// decision wins and a later one cannot overturn it. `decided_by_name` is the
/// decider's user name as the instance recorded it beside `decided_by`.
/// `applied` is present only on the recorded allow of a settings proposal
/// (`propose_settings_change`) and says, part by part, what it changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalDecisionResponse {
    pub call_id: CallId,
    pub recording: DecisionRecording,
    pub outcome: ApprovalOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by_name: Option<String>,
    pub decided_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied: Option<SettingsApplied>,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by_name: Option<String>,
    pub decided_at: DateTime<Utc>,
}
