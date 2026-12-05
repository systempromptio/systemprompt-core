//! The inputs a remote role's governed call needs besides the decision.
//!
//! The manifest's tool policy for the tool, whether the server is still an
//! enabled internal server of the manifest (a held allow or a standing grant
//! admits nothing on any other), and the held-call ledger's answer for a call
//! that needs its owner's approval.
//!
//! The ledger is the agent-runs member's (`DynHeldCallLedger`), read only as
//! the sealed value conferred under the reserved `held-call-ledger` row; a
//! host without it, a ledger any other member provided, a role credential
//! naming no session, or a ledger that cannot be read has no answer, and the
//! proxy refuses the call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::reserved::ConferralRow;
use systemprompt_identifiers::{CallId, McpServerId, McpToolName, ServiceName};
use systemprompt_loader::ServicesState;
use systemprompt_models::RequestContext;
use systemprompt_models::bridge::ids::ToolPolicy;
use systemprompt_models::mcp::McpServerType;
use systemprompt_models::sessions::role_context;
use systemprompt_provider_contracts::MissingDependency;
use systemprompt_runtime::AppContext;
use systemprompt_traits::{
    DynHeldCallLedger, HeldCallAdmission, HeldCallClaim, HeldCallRefusal, HeldHolder,
};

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

pub(super) fn enabled_internal(ctx: &AppContext, service: &ServiceName) -> bool {
    ctx.kernel()
        .state()
        .get::<ServicesState>()
        .inspect_err(|error| tracing::warn!(%error, %service, "no services view"))
        .is_ok_and(|services| {
            services
                .view()
                .config()
                .mcp_servers
                .get(service.as_str())
                .is_some_and(|server| {
                    server.enabled && matches!(server.server_type, McpServerType::Internal)
                })
        })
}

pub(super) struct HeldCheck<'a> {
    pub service: &'a ServiceName,
    pub tool: &'a McpToolName,
    pub held: Option<&'a CallId>,
    // JSON: the tool's arguments as the role sends them.
    pub arguments: &'a serde_json::Value,
}

fn ledger(ctx: &AppContext, service: &ServiceName) -> Option<DynHeldCallLedger> {
    let state = ctx.kernel().state();
    let conferred = state
        .conferral_of::<DynHeldCallLedger>()
        .is_some_and(|conferred| conferred.row == ConferralRow::HeldCallLedger.name());
    if !conferred || !state.is_sealed::<DynHeldCallLedger>() {
        tracing::warn!(%service, "no held-call ledger is conferred on the proxy");
        return None;
    }
    state.find::<DynHeldCallLedger>().map(Arc::clone)
}

pub(super) async fn admit(
    ctx: &AppContext,
    caller: &RequestContext,
    check: HeldCheck<'_>,
) -> Option<HeldCallAdmission> {
    let Some(context_id) = caller.caller_purpose().and_then(role_context) else {
        return Some(HeldCallAdmission::Refused(HeldCallRefusal::OtherSession));
    };
    let server = McpServerId::try_new(check.service.as_str())
        .inspect_err(|error| tracing::warn!(%error, service = %check.service, "no MCP server id"))
        .ok()?;
    let ledger = ledger(ctx, check.service)?;
    ledger
        .admit(HeldCallClaim {
            holder: HeldHolder::Session(&context_id),
            owner: caller.user_id(),
            call_id: check.held,
            server: &server,
            tool: check.tool,
            arguments: check.arguments,
        })
        .await
        .inspect_err(|error| {
            tracing::warn!(%error, service = %check.service, "the held-call ledger could not be read");
        })
        .ok()
}
