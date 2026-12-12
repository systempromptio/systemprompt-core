//! How one proxied MCP tool call is put to the governance engine.
//!
//! [`tool_access_scope`] reads the caller's scope for the tool: `admin` from
//! its roles, the narrow member-admin scope when the caller holds that
//! permission and the tool's server declares the tool in that class, and the
//! role-derived scope otherwise. [`evaluate_tool`] charges and evaluates the
//! call under that scope.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::policy::{
    AccessScope, AgentScope, Evaluation, GovernanceEngine, GovernedInput, GovernedTarget,
    PolicyRequest,
};
use systemprompt_identifiers::{CallId, McpToolName, ServiceName};
use systemprompt_loader::ServicesState;
use systemprompt_models::RequestContext;
use systemprompt_models::auth::Permission;
use systemprompt_provider_contracts::MissingDependency;
use systemprompt_runtime::AppContext;
use systemprompt_traits::ConfigWatch;

pub(super) struct ToolCall<'a> {
    pub(super) target: &'a McpToolName,
    pub(super) input: &'a GovernedInput,
    pub(super) call_id: &'a CallId,
    pub(super) scope: AccessScope,
}

pub(super) async fn evaluate_tool(
    ctx: &AppContext,
    request: &RequestContext,
    call: ToolCall<'_>,
) -> Result<Evaluation, MissingDependency> {
    let roles = request
        .user
        .as_ref()
        .map(|user| user.roles.clone())
        .unwrap_or_default();
    let governance = ctx
        .kernel()
        .state()
        .get::<ConfigWatch<GovernanceEngine>>()?
        .get();
    Ok(governance
        .charge_and_evaluate(PolicyRequest {
            target: GovernedTarget::Tool {
                tool: call.target.clone(),
            },
            agent_scope: AgentScope::User {
                user_id: request.user_id().clone(),
            },
            access_scope: call.scope,
            roles: &roles,
            session_id: request.session_id(),
            user_id: request.user_id(),
            input: call.input,
            call_id: call.call_id,
        })
        .await)
}

pub(super) fn access_scope(request: &RequestContext) -> AccessScope {
    request
        .user
        .as_ref()
        .map_or(AccessScope::User, |u| AccessScope::from_roles(&u.roles))
}

pub(super) fn tool_access_scope(
    ctx: &AppContext,
    request: &RequestContext,
    service: &ServiceName,
    tool: &str,
) -> AccessScope {
    let scope = access_scope(request);
    if scope == AccessScope::Admin {
        return scope;
    }
    let holds = request
        .user
        .as_ref()
        .is_some_and(|user| user.permissions.contains(&Permission::AdminMember));
    if holds && declares_admin_member(ctx, service, tool) {
        AccessScope::AdminMember
    } else {
        scope
    }
}

fn declares_admin_member(ctx: &AppContext, service: &ServiceName, tool: &str) -> bool {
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
                .is_some_and(|deployment| deployment.admits_admin_member(tool))
        })
}
