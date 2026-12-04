//! The two inputs a remote role's governed call needs besides the decision:
//! the manifest's tool policy for the tool, and the held-call ledger's
//! answer for a call that needs its owner's approval.
//!
//! The ledger is the agent-runs member's (`DynHeldCallLedger`); a host
//! without it, a role credential naming no session, or a ledger that cannot
//! be read has no answer, and the proxy refuses the call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{CallId, McpToolName, ServiceName};
use systemprompt_loader::ServicesState;
use systemprompt_models::RequestContext;
use systemprompt_models::bridge::ids::ToolPolicy;
use systemprompt_models::sessions::role_context;
use systemprompt_provider_contracts::MissingDependency;
use systemprompt_runtime::AppContext;
use systemprompt_traits::{DynHeldCallLedger, HeldCallAdmission, HeldCallClaim, HeldCallRefusal};

pub(super) fn tool_policy(
    ctx: &AppContext,
    service: &ServiceName,
    tool: &McpToolName,
) -> Result<Option<ToolPolicy>, MissingDependency> {
    Ok(ctx
        .kernel()
        .state()
        .get::<ServicesState>()?
        .view()
        .config()
        .mcp_servers
        .get(service.as_str())
        .and_then(|deployment| deployment.policy_for_tool(tool.as_str())))
}

pub(super) struct HeldCheck<'a> {
    pub service: &'a ServiceName,
    pub tool: &'a McpToolName,
    pub held: Option<&'a CallId>,
    // JSON: the tool's arguments as the role sends them.
    pub arguments: &'a serde_json::Value,
}

pub(super) async fn admit(
    ctx: &AppContext,
    caller: &RequestContext,
    check: HeldCheck<'_>,
) -> Option<HeldCallAdmission> {
    let Some(context_id) = caller.caller_purpose().and_then(role_context) else {
        return Some(HeldCallAdmission::Refused(HeldCallRefusal::OtherSession));
    };
    let ledger = ctx
        .kernel()
        .state()
        .get::<DynHeldCallLedger>()
        .inspect_err(
            |error| tracing::warn!(%error, service = %check.service, "no held-call ledger"),
        )
        .ok()?;
    ledger
        .admit(HeldCallClaim {
            context_id: &context_id,
            owner: caller.user_id(),
            call_id: check.held,
            server: check.service,
            tool: check.tool,
            arguments: check.arguments,
        })
        .await
        .inspect_err(|error| {
            tracing::warn!(%error, service = %check.service, "the held-call ledger could not be read");
        })
        .ok()
}
