//! Policy-chain evaluation of a proxied MCP tool call before it leaves the
//! gateway.
//!
//! [`KernelCallGovernor`] is the [`ProxiedCallGovernor`] the engine hands an
//! external upstream: the upstream classifies the JSON-RPC frame, the kernel
//! evaluates the named tool against the governance engine and records the
//! decision; a call naming no valid tool is recorded as a policy violation
//! and refused. The same evaluation and record (`decide`) govern a remote
//! role's `tools/call` to a managed server (the sibling `role_call` module),
//! which also records each call it refuses before the server
//! (`record_refusal`) and each call a held allow or a standing grant admits
//! (`record_admission`, which reports whether the record was written, so an
//! admission without its record is refused), naming the policy that settled
//! it in the recorded chain. That evaluation is the one place a role's call is
//! charged against the rate rules.
//! The recorded principal carries the credential's caller purpose, so a
//! role's calls are told apart from its owner's. A caller without `admin`
//! that holds `admin:member` is evaluated as [`AccessScope::AdminMember`]
//! only for a tool its server declares in that class
//! (`Deployment::admits_admin_member`); for every other tool its scope is
//! read from its roles as before.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use std::borrow::Cow;
use systemprompt_database::DbPool;
use systemprompt_extension::router::{GovernedToolCall, ProxiedCallGovernor, ProxyBackendError};
use systemprompt_governance::authz::{Decision, DenyReason, MatchedBy};
use systemprompt_governance::policy::{
    AccessScope, AgentScope, AuditOrigin, AuditTarget, ChainEntryOutcome, ChainEntryResult,
    DecisionAudit, Evaluation, GovernanceEngine, GovernedInput, GovernedTarget, McpToolInput,
    PolicyRequest, PrincipalSnapshot, record_decision,
};
use systemprompt_identifiers::{CallId, McpToolName, PolicyId, ServiceName};
use systemprompt_loader::ServicesState;
use systemprompt_models::RequestContext;
use systemprompt_models::auth::Permission;
use systemprompt_provider_contracts::MissingDependency;
use systemprompt_runtime::AppContext;
use systemprompt_traits::ConfigWatch;

pub(super) struct KernelCallGovernor<'a> {
    ctx: &'a AppContext,
}

impl<'a> KernelCallGovernor<'a> {
    pub(super) const fn new(ctx: &'a AppContext) -> Self {
        Self { ctx }
    }
}

#[async_trait]
impl ProxiedCallGovernor for KernelCallGovernor<'_> {
    async fn enforce(
        &self,
        caller: &RequestContext,
        service: &ServiceName,
        call: GovernedToolCall<'_>,
    ) -> Result<(), ProxyBackendError> {
        match call {
            GovernedToolCall::Valid { tool, arguments } => {
                match decide(self.ctx, caller, service, tool, arguments).await {
                    Some(decision) if decision.permits() => Ok(()),
                    _ => Err(ProxyBackendError::Forbidden),
                }
            },
            GovernedToolCall::InvalidName { raw_name } => {
                record_invalid_name(self.ctx, caller, service, raw_name).await;
                Err(ProxyBackendError::Forbidden)
            },
        }
    }
}

pub(super) async fn decide(
    ctx: &AppContext,
    request: &RequestContext,
    service: &ServiceName,
    tool: &str,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    arguments: serde_json::Value,
) -> Option<Decision> {
    let call_id = CallId::generate();
    let scope = tool_access_scope(ctx, request, service, tool);
    let target = McpToolName::try_new(format!("mcp__{service}__{tool}"))
        .inspect_err(|error| tracing::warn!(%error, %service, "MCP tool name rejected"))
        .ok()?;
    let input = GovernedInput::tool_arguments(McpToolInput::new(arguments));
    let evaluation = evaluate_tool(
        ctx,
        request,
        ToolCall {
            target: &target,
            input: &input,
            call_id: &call_id,
            scope,
        },
    )
    .await
    .inspect_err(|error| tracing::warn!(%error, %service, "MCP governance failed"))
    .ok()?;
    let decision = evaluation.decision.clone();
    let record = DecisionAudit {
        id: call_id.to_string(),
        call_id: call_id.clone(),
        origin: AuditOrigin::Governed,
        decision: evaluation.decision,
        principal: principal(request, scope),
        target: AuditTarget {
            tool_name: target,
            plugin_id: None,
            tool_use_id: None,
        },
        chain: evaluation.chain,
        approver: None,
        act_chain: request.auth.act_chain.clone(),
        context_id: Some(request.context_id().clone()),
        trace_id: Some(request.trace_id().clone()),
    };
    let pool = ctx
        .kernel()
        .state()
        .get::<DbPool>()
        .inspect_err(|error| tracing::warn!(%error, %service, "MCP governance failed"))
        .ok()?
        .write_pool();
    record_decision(&pool, &record)
        .await
        .inspect_err(|error| tracing::warn!(%error, %service, "MCP governance failed"))
        .ok()?;
    Some(decision)
}

struct ToolCall<'a> {
    target: &'a McpToolName,
    input: &'a GovernedInput,
    call_id: &'a CallId,
    scope: AccessScope,
}

async fn evaluate_tool(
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

fn access_scope(request: &RequestContext) -> AccessScope {
    request
        .user
        .as_ref()
        .map_or(AccessScope::User, |u| AccessScope::from_roles(&u.roles))
}

fn tool_access_scope(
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

const RAW_NAME_AUDIT_LIMIT: usize = 128;

pub(super) async fn record_invalid_name(
    ctx: &AppContext,
    request: &RequestContext,
    service: &ServiceName,
    raw_name: Option<&str>,
) {
    let shown: String = raw_name
        .unwrap_or_default()
        .chars()
        .take(RAW_NAME_AUDIT_LIMIT)
        .collect();
    record_refusal(
        ctx,
        request,
        &Settled {
            service,
            tool: "",
            policy: INVALID_TOOL_NAME_POLICY,
            detail: format!("tools/call names no valid tool (received {shown:?})"),
        },
    )
    .await;
}

pub(super) struct Settled<'a> {
    pub service: &'a ServiceName,
    pub tool: &'a str,
    pub policy: &'a str,
    pub detail: String,
}

pub(super) async fn record_refusal(
    ctx: &AppContext,
    request: &RequestContext,
    refused: &Settled<'_>,
) {
    let decision = Decision::Deny {
        reason: DenyReason::PolicyViolation {
            policy: refused.policy.to_owned(),
            detail: Cow::Owned(refused.detail.clone()),
        },
    };
    if !record_settled(ctx, request, refused, decision, ChainEntryResult::Fail).await {
        tracing::debug!(
            policy = refused.policy,
            "the refusal stands without its record"
        );
    }
}

pub(super) async fn record_admission(
    ctx: &AppContext,
    request: &RequestContext,
    admitted: &Settled<'_>,
) -> bool {
    let decision = Decision::Allow {
        matched_by: MatchedBy::PolicyAllow {
            policy_id: PolicyId::new(admitted.policy),
            detail: Cow::Owned(admitted.detail.clone()),
        },
    };
    record_settled(ctx, request, admitted, decision, ChainEntryResult::Pass).await
}

async fn record_settled(
    ctx: &AppContext,
    request: &RequestContext,
    settled: &Settled<'_>,
    decision: Decision,
    result: ChainEntryResult,
) -> bool {
    let service = settled.service;
    let Ok(target) = McpToolName::try_new(format!("mcp__{service}__{}", settled.tool)) else {
        tracing::warn!(%service, "MCP tools/call settled without an audit target");
        return false;
    };
    let call_id = CallId::generate();
    let record = DecisionAudit {
        id: call_id.to_string(),
        call_id: call_id.clone(),
        origin: AuditOrigin::Governed,
        decision,
        principal: principal(request, access_scope(request)),
        target: AuditTarget {
            tool_name: target,
            plugin_id: None,
            tool_use_id: None,
        },
        chain: vec![ChainEntryOutcome {
            policy_id: PolicyId::new(settled.policy),
            result,
            detail: settled.detail.clone(),
            duration_ms: 0.0,
        }],
        approver: None,
        act_chain: request.auth.act_chain.clone(),
        context_id: Some(request.context_id().clone()),
        trace_id: Some(request.trace_id().clone()),
    };
    let pool = match ctx.kernel().state().get::<DbPool>() {
        Ok(pool) => pool.write_pool(),
        Err(error) => {
            tracing::warn!(%error, %service, "Settled MCP tools/call could not be audited");
            return false;
        },
    };
    match record_decision(&pool, &record).await {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, %service, "Settled MCP tools/call could not be audited");
            false
        },
    }
}

const INVALID_TOOL_NAME_POLICY: &str = "tool_name_validation";

fn principal(request: &RequestContext, scope: AccessScope) -> PrincipalSnapshot {
    PrincipalSnapshot {
        user_id: request.user_id().clone(),
        session_id: request.session_id().clone(),
        agent_session: None,
        agent_id: None,
        agent_scope: scope,
        client_id: request.client_id().cloned(),
        caller_purpose: request.caller_purpose().map(str::to_owned),
    }
}
