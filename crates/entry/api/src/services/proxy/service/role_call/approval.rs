//! The inputs a remote role's governed call needs besides the decision.
//!
//! The manifest's tool policy for the tool, whether the server is still an
//! enabled internal server of the manifest (a held allow or a standing grant
//! admits nothing on any other), and the held-call ledger's answer for a call
//! that needs its owner's approval. The ledger is also the one the hold of
//! any other caller's governed call (the sibling `caller` module) asks.
//!
//! The owner's approval default is read from the same ledger
//! ([`asks_every_time`]): under `ask_every_time` a call the chain would
//! forward needs the owner's approval too. A host with no conferred ledger
//! keeps the rules' decision (no store answers the value there) and warns
//! once that no approval default is enforced on it; a ledger
//! that cannot read the value holds the call, so an unread value never lets
//! a call through that the owner asked to be asked about.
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

use systemprompt_extension::reserved::HELD_CALL_LEDGER_ROW;
use systemprompt_identifiers::{CallId, McpServerId, McpToolName, ServiceName, UserId};
use systemprompt_loader::ServicesState;
use systemprompt_models::RequestContext;
use systemprompt_models::bridge::ids::ToolPolicy;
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
                .enabled_internal_mcp(service.as_str())
                .is_some()
        })
}

pub(super) struct HeldCheck<'a> {
    pub service: &'a ServiceName,
    pub tool: &'a McpToolName,
    pub held: Option<&'a CallId>,
    // JSON: the tool's arguments as the role sends them.
    pub arguments: &'a serde_json::Value,
}

fn conferred_ledger(ctx: &AppContext) -> Option<DynHeldCallLedger> {
    let state = ctx.kernel().state();
    let conferred = state
        .conferral_of::<DynHeldCallLedger>()
        .is_some_and(|conferred| conferred.row == HELD_CALL_LEDGER_ROW.as_str());
    if !conferred || !state.is_sealed::<DynHeldCallLedger>() {
        return None;
    }
    state.find::<DynHeldCallLedger>().map(Arc::clone)
}

pub(super) fn ledger(ctx: &AppContext, service: &ServiceName) -> Option<DynHeldCallLedger> {
    let ledger = conferred_ledger(ctx);
    if ledger.is_none() {
        tracing::warn!(%service, "no held-call ledger is conferred on the proxy");
    }
    ledger
}

pub(super) async fn asks_every_time(
    ctx: &AppContext,
    owner: &UserId,
    service: &ServiceName,
) -> bool {
    let Some(ledger) = conferred_ledger(ctx) else {
        tracing::debug!(
            %service,
            "no held-call ledger is conferred, so no person's approval default is enforced on this host"
        );
        return false;
    };
    match ledger.approval_default(owner).await {
        Ok(chosen) => chosen.asks_every_time(),
        Err(error) => {
            tracing::warn!(
                %error,
                %service,
                "the owner's approval default could not be read, so the call is held"
            );
            true
        },
    }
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
