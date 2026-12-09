//! A remote role's governed `tools/call`.
//!
//! The governance decision (the one evaluation that charges the call), the
//! manifest's tool policy, the held-call ledger for a call that needs its
//! owner's approval, and the record of every refusal and admission. A call
//! the chain and the tool policy would forward needs its owner's approval
//! too when the owner's approval default is `ask_every_time`, and then only
//! the held call it names admits it: a standing grant given earlier does not.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{CallId, McpToolName, ServiceName};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::APPROVAL_REQUIRED;
use systemprompt_runtime::AppContext;
use systemprompt_traits::{HeldCallAdmission, HeldCallRefusal};

use super::super::external_governance::{Settled, decide, record_admission, record_refusal};
use super::approval::{self, HeldCheck};
use super::verdict::{RoleVerdict, admitted, verdict};

const SERVER_DISABLED: &str = "approval_server_disabled";
const HELD_CALL_POLICY: &str = "held_call_approval";
const TOOL_POLICY: &str = "tool_policy";
const GOVERNANCE_POLICY: &str = "governance_chain";

pub(super) struct Call<'a> {
    pub service: &'a ServiceName,
    pub tool: &'a McpToolName,
    pub held: Option<&'a CallId>,
}

pub(super) async fn govern_call(
    ctx: &AppContext,
    caller: &RequestContext,
    call: Call<'_>,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    arguments: serde_json::Value,
) -> Option<(&'static str, String)> {
    let policy = approval::tool_policy(ctx, call.service, call.tool)
        .inspect_err(|error| tracing::warn!(%error, service = %call.service, "no tool policy"));
    let decision = decide(
        ctx,
        caller,
        call.service,
        call.tool.as_str(),
        arguments.clone(),
    )
    .await;
    let judged = policy.map_or_else(
        |_| verdict(None, None),
        |policy| verdict(decision.as_ref(), policy),
    );
    let asks = matches!(judged, RoleVerdict::Forward)
        && approval::asks_every_time(ctx, caller.user_id(), call.service).await;
    let judged = if asks {
        RoleVerdict::NeedsApproval
    } else {
        judged
    };
    let settled = match judged {
        RoleVerdict::NeedsApproval => approve(ctx, caller, &call, &arguments, asks).await,
        other => other,
    };
    let settled = match settled {
        RoleVerdict::Refuse { reason, .. }
            if reason == HeldCallRefusal::Missing.reason() && call.held.is_none() =>
        {
            RoleVerdict::Refuse {
                reason: APPROVAL_REQUIRED,
                message: "this call needs its owner's approval: ask the owner, then call again naming the held call".to_owned(),
            }
        },
        other => other,
    };
    let (reason, message) = match settled {
        RoleVerdict::Forward => return None,
        RoleVerdict::NeedsApproval => (
            "approval_missing",
            "this call needs its owner's approval".to_owned(),
        ),
        RoleVerdict::Refuse { reason, message } => (reason, message),
    };
    if reason != "policy_denied" {
        let refused = Settled {
            service: call.service,
            tool: call.tool.as_str(),
            policy: refusing_policy(reason),
            detail: reason.to_owned(),
        };
        record_refusal(ctx, caller, &refused).await;
    }
    Some((reason, message))
}

fn refusing_policy(reason: &str) -> &'static str {
    if reason.starts_with("approval_") {
        HELD_CALL_POLICY
    } else if reason == "governance_unavailable" {
        GOVERNANCE_POLICY
    } else {
        TOOL_POLICY
    }
}

async fn approve(
    ctx: &AppContext,
    caller: &RequestContext,
    call: &Call<'_>,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    arguments: &serde_json::Value,
    asks_every_time: bool,
) -> RoleVerdict {
    if !approval::enabled_internal(ctx, call.service) {
        return RoleVerdict::Refuse {
            reason: SERVER_DISABLED,
            message: "the server is no longer an enabled internal server, so no approval admits a call to it"
                .to_owned(),
        };
    }
    let check = HeldCheck {
        service: call.service,
        tool: call.tool,
        held: call.held,
        arguments,
    };
    let admission = match approval::admit(ctx, caller, check).await {
        Some(HeldCallAdmission::Standing) if asks_every_time => {
            Some(HeldCallAdmission::Refused(HeldCallRefusal::Missing))
        },
        other => other,
    };
    let admitted_by = match (admission, call.held) {
        (Some(HeldCallAdmission::Spent), Some(held)) => Some(format!("held call {held}")),
        (Some(HeldCallAdmission::Standing), _) => Some("the session's standing grant".to_owned()),
        _ => None,
    };
    let recorded = match admitted_by {
        Some(detail) => {
            let record = Settled {
                service: call.service,
                tool: call.tool.as_str(),
                policy: HELD_CALL_POLICY,
                detail,
            };
            record_admission(ctx, caller, &record).await
        },
        None => false,
    };
    admitted(admission, recorded)
}
