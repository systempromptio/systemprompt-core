//! What the proxy does with a remote role's governed `tools/call`.
//!
//! The governance decision and the manifest's tool policy say forward, refuse
//! or check the held call; the held-call ledger's answer says forward or
//! refuse, and an admission is forwarded only once its record is written. A
//! call of any other caller the chain holds is answered pending ([`pending`],
//! code [`CALL_PENDING`]) with the held call's id until its owner decides.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::authz::Decision;
use systemprompt_identifiers::CallId;
use systemprompt_models::bridge::ids::ToolPolicy;
use systemprompt_traits::HeldCallAdmission;

pub const ROLE_CALL_REFUSED: i64 = -32001;

pub const CALL_PENDING: i64 = -32002;

/// What the proxy does with a governed call: forward it, check the held call
/// it names, or answer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleVerdict {
    Forward,
    NeedsApproval,
    Refuse {
        reason: &'static str,
        message: String,
    },
}

impl RoleVerdict {
    fn refuse(reason: &'static str, message: impl Into<String>) -> Self {
        Self::Refuse {
            reason,
            message: message.into(),
        }
    }
}

#[must_use]
pub fn verdict(decision: Option<&Decision>, policy: Option<ToolPolicy>) -> RoleVerdict {
    match (decision, policy) {
        (None, _) => RoleVerdict::refuse(
            "governance_unavailable",
            "the call could not be checked against the governance policy",
        ),
        (Some(Decision::Deny { reason }), _) => RoleVerdict::refuse(
            "policy_denied",
            format!("the governance policy refused this call: {reason}"),
        ),
        (Some(_), Some(ToolPolicy::Deny)) => RoleVerdict::refuse(
            "tool_policy_denied",
            "the server's tool policy denies this tool",
        ),
        (Some(Decision::Pending { .. }), _) | (Some(_), Some(ToolPolicy::Prompt) | None) => {
            RoleVerdict::NeedsApproval
        },
        (Some(Decision::Allow { .. } | Decision::Warn { .. }), Some(ToolPolicy::Allow)) => {
            RoleVerdict::Forward
        },
    }
}

#[must_use]
pub fn admitted(admission: Option<HeldCallAdmission>, recorded: bool) -> RoleVerdict {
    match admission {
        Some(HeldCallAdmission::Spent | HeldCallAdmission::Standing) if recorded => {
            RoleVerdict::Forward
        },
        Some(HeldCallAdmission::Spent | HeldCallAdmission::Standing) => RoleVerdict::refuse(
            "approval_unrecorded",
            "the call's admission could not be recorded",
        ),
        Some(HeldCallAdmission::Refused(refusal)) => RoleVerdict::refuse(
            refusal.reason(),
            "this call needs its owner's approval, and it names no allowed held call for it",
        ),
        None => RoleVerdict::refuse(
            "approval_unavailable",
            "the call's approval could not be checked",
        ),
    }
}

#[must_use]
// JSON: a JSON-RPC 2.0 error response for a call held for its owner's approval.
pub fn pending(id: &serde_json::Value, call_id: &CallId) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": CALL_PENDING,
            "message": "this call has not run: it waits for the approval of the signed-in person who asked for it, given in their own app, and no one else decides it. Call it again with the same arguments once they have allowed it",
            "data": { "reason": "approval_pending", "call_id": call_id },
        },
    })
}

#[must_use]
// JSON: a JSON-RPC 2.0 error response for the refused frame.
pub fn refusal(id: &serde_json::Value, reason: &str, message: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": ROLE_CALL_REFUSED,
            "message": message,
            "data": { "reason": reason },
        },
    })
}
