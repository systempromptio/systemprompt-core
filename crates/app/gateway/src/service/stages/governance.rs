//! Governance evaluation for gateway prompts and the decision-audit write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::borrow::Cow;

use systemprompt_database::DbPool;
use systemprompt_governance::authz::types::{Decision, DenyReason};
use systemprompt_governance::policy::{
    AgentScope, AuditOrigin, AuditTarget, ChainEntryOutcome, ChainEntryResult, DecisionAudit,
    Evaluation, GovernanceEngine, GovernedInput, GovernedTarget, PolicyRequest, PrincipalSnapshot,
    record_decision,
};
use systemprompt_identifiers::{CallId, McpToolName, PolicyId, SessionId};
use systemprompt_traits::RepositoryError;

pub(in crate::service) const QUOTA_POLICY_LABEL: &str = "quota";

use super::recovery::{PromptRecovery, PromptRepair, govern_prompt};
use crate::audit::{GatewayAudit, GatewayRequestContext};
use crate::protocol::canonical::CanonicalRequest;
use crate::protocol::outbound::PreparedBody;

pub(super) async fn record_governance_decision(
    db: &DbPool,
    audit: &GatewayAudit,
    evaluation: Evaluation,
    call_id: CallId,
    session_id: SessionId,
) -> Result<(), RepositoryError> {
    let ctx = &audit.ctx;
    let decision_audit = DecisionAudit {
        id: uuid::Uuid::new_v4().to_string(),
        call_id,
        origin: AuditOrigin::Governed,
        decision: evaluation.decision,
        principal: PrincipalSnapshot {
            user_id: ctx.user_id.clone(),
            session_id,
            agent_session: None,
            agent_id: None,
            agent_scope: ctx.access_scope,
            client_id: ctx.client_id.clone(),
            caller_purpose: None,
        },
        target: AuditTarget {
            tool_name: McpToolName::new(GovernedTarget::Prompt.as_str()),
            plugin_id: None,
            tool_use_id: None,
        },
        chain: evaluation.chain,
        approver: None,
        act_chain: Vec::new(),
        context_id: Some(ctx.context_id.clone()),
        trace_id: ctx.trace_id.clone(),
    };
    let Some(decision_audit) = audit.stash_decision(decision_audit) else {
        return Ok(());
    };
    let pool = db.write_pool();
    record_decision(&pool, &decision_audit).await?;
    Ok(())
}

pub(in crate::service) async fn record_quota_warning(
    db: &DbPool,
    audit: &GatewayAudit,
    message: &str,
) -> Result<(), RepositoryError> {
    let ctx = &audit.ctx;
    let session_id = ctx.session_id.clone().unwrap_or_else(SessionId::system);
    let call_id = CallId::new(ctx.ai_request_id.as_str());
    let reason = DenyReason::PolicyViolation {
        policy: QUOTA_POLICY_LABEL.to_owned(),
        detail: Cow::Owned(message.to_owned()),
    };
    let evaluation = Evaluation {
        decision: Decision::Warn { reason },
        chain: vec![ChainEntryOutcome {
            policy_id: PolicyId::new(QUOTA_POLICY_LABEL),
            result: ChainEntryResult::Warn,
            detail: message.to_owned(),
            duration_ms: 0.0,
        }],
    };
    record_governance_decision(db, audit, evaluation, call_id, session_id).await
}

pub(super) struct PromptEvaluation {
    pub(super) evaluation: Evaluation,
    pub(super) call_id: CallId,
    pub(super) session_id: SessionId,
    pub(super) recovery_count: usize,
    pub(super) recovery_locations: Vec<String>,
}

pub(super) async fn evaluate_prompt(
    governance: &GovernanceEngine,
    ctx: &GatewayRequestContext,
    request: &mut CanonicalRequest,
    body: &mut PreparedBody,
    repair: PromptRepair,
) -> PromptEvaluation {
    let session_id = ctx.session_id.clone().unwrap_or_else(SessionId::system);
    let call_id = CallId::new(ctx.ai_request_id.as_str());
    let input = GovernedInput::prompt_parts([]);
    let charged = governance
        .charge(PolicyRequest {
            target: GovernedTarget::Prompt,
            agent_scope: AgentScope::User {
                user_id: ctx.user_id.clone(),
            },
            access_scope: ctx.access_scope,
            roles: &[],
            session_id: &session_id,
            user_id: &ctx.user_id,
            input: &input,
            call_id: &call_id,
        })
        .await;
    let PromptRecovery {
        evaluation,
        recovery_count,
        recovery_locations,
    } = govern_prompt(governance, &charged.context(), request, body, repair);

    PromptEvaluation {
        evaluation,
        call_id,
        session_id,
        recovery_count,
        recovery_locations,
    }
}
