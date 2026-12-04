//! What the proxy does with a remote role's governed `tools/call`: the
//! governance decision and the manifest's tool policy say forward, refuse or
//! check the held call; the held-call ledger's answer says forward or refuse.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::authz::Decision;
use systemprompt_models::bridge::ids::ToolPolicy;
use systemprompt_traits::HeldCallAdmission;

pub const ROLE_CALL_REFUSED: i64 = -32001;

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
pub fn admitted(admission: Option<HeldCallAdmission>) -> RoleVerdict {
    match admission {
        Some(HeldCallAdmission::Spent | HeldCallAdmission::Standing) => RoleVerdict::Forward,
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
