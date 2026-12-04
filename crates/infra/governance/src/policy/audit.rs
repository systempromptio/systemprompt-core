//! Audit blob for governed-call decisions.
//!
//! [`DecisionAudit`] is the typed shape serialized whole into
//! `governance_decisions.evaluated_rules`; the flat columns (`decision`,
//! `reason`, `policy`) are derived from it by [`record_decision`], which
//! delegates to the canonical
//! [`insert_governance_decision`] writer. The serialized shape is a persisted
//! contract rendered by dashboards
//! — field renames here are schema changes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Serialize;
use sqlx::PgPool;
use systemprompt_identifiers::{
    Actor, AgentId, CallId, ClientId, ContextId, McpToolName, PluginId, PolicyId, SessionId,
    ToolUseId, TraceId, UserId,
};
use systemprompt_models::errors::RepositoryError;

use crate::authz::types::{Decision, DecisionTag, MatchedBy};
use crate::authz::{GovernanceDecisionRecord, insert_governance_decision};
use crate::policy::AccessScope;

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(tag = "result", rename_all = "lowercase")]
pub enum ChainEntryResult {
    Pass,
    Fail,
    Warn,
    Disabled,
    Skip,
    Hold,
}

/// One traced chain entry: which policy, what it decided, and what it cost.
#[derive(Debug, Serialize, Clone)]
pub struct ChainEntryOutcome {
    pub policy_id: PolicyId,
    #[serde(flatten)]
    pub result: ChainEntryResult,
    pub detail: String,
    pub duration_ms: f64,
}

/// Who the decision was made for, as verified from the credential; an
/// identity the caller merely claims about itself never enters it.
#[derive(Debug, Serialize, Clone)]
pub struct PrincipalSnapshot {
    pub user_id: UserId,
    pub session_id: SessionId,
    pub agent_session: Option<SessionId>,
    pub agent_id: Option<AgentId>,
    pub agent_scope: AccessScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<ClientId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caller_purpose: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct AuditTarget {
    pub tool_name: McpToolName,
    pub plugin_id: Option<PluginId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<ToolUseId>,
}

#[derive(Debug, Serialize, Clone)]
pub struct ApproverStamp {
    pub user_id: UserId,
    pub username: String,
    pub decided_at: chrono::DateTime<chrono::Utc>,
    pub action: &'static str,
}

/// Whether an audit row is the first judgement of a call or a later
/// enforcement point re-verifying it.
#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuditOrigin {
    Governed,
    Reverified,
}

#[derive(Debug, Serialize, Clone)]
pub struct DecisionAudit {
    pub id: String,
    pub call_id: CallId,
    pub origin: AuditOrigin,
    pub decision: Decision,
    pub principal: PrincipalSnapshot,
    pub target: AuditTarget,
    pub chain: Vec<ChainEntryOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approver: Option<ApproverStamp>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub act_chain: Vec<Actor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_id: Option<ContextId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<TraceId>,
}

fn allow_policy_label(chain: &[ChainEntryOutcome]) -> &'static str {
    if !chain.is_empty() && chain.iter().all(|e| e.result == ChainEntryResult::Disabled) {
        return "governance_disabled";
    }
    "default_allow"
}

fn approved_policy_label(audit: &DecisionAudit) -> Option<String> {
    audit.approver.as_ref()?;
    audit
        .chain
        .iter()
        .find(|e| e.result == ChainEntryResult::Pass)
        .map(|e| e.policy_id.as_str().to_owned())
}

fn settled_policy_label(audit: &DecisionAudit) -> Option<String> {
    let Decision::Allow {
        matched_by: MatchedBy::PolicyAllow { policy_id, .. },
    } = &audit.decision
    else {
        return None;
    };
    match audit.chain.as_slice() {
        [only]
            if audit.origin == AuditOrigin::Governed
                && only.result == ChainEntryResult::Pass
                && only.policy_id == *policy_id =>
        {
            Some(policy_id.as_str().to_owned())
        },
        _ => None,
    }
}

#[derive(Serialize)]
struct VersionedAudit<'a> {
    #[serde(flatten)]
    audit: &'a DecisionAudit,
    detector_version: &'static str,
}

fn decision_fields(audit: &DecisionAudit) -> (DecisionTag, String, String) {
    match &audit.decision {
        Decision::Allow { .. } => (
            DecisionTag::Allow,
            String::new(),
            approved_policy_label(audit)
                .or_else(|| settled_policy_label(audit))
                .unwrap_or_else(|| allow_policy_label(&audit.chain).to_owned()),
        ),
        Decision::Deny { reason } => {
            let policy_str = audit
                .chain
                .iter()
                .find(|e| e.result == ChainEntryResult::Fail)
                .map_or_else(|| "unknown".to_owned(), |e| e.policy_id.as_str().to_owned());
            (DecisionTag::Deny, reason.to_string(), policy_str)
        },
        Decision::Warn { reason } => {
            let policy_str = audit
                .chain
                .iter()
                .find(|e| e.result == ChainEntryResult::Warn)
                .map_or_else(|| "unknown".to_owned(), |e| e.policy_id.as_str().to_owned());
            (DecisionTag::Warn, reason.to_string(), policy_str)
        },
        Decision::Pending { reason } => {
            let policy_str = audit
                .chain
                .iter()
                .find(|e| e.result == ChainEntryResult::Hold)
                .map_or_else(|| "unknown".to_owned(), |e| e.policy_id.as_str().to_owned());
            (DecisionTag::Pending, reason.to_string(), policy_str)
        },
    }
}

pub async fn record_decision(pool: &PgPool, audit: &DecisionAudit) -> Result<(), RepositoryError> {
    record_decision_with(pool, audit).await
}

pub async fn record_decision_with<'e, E>(
    executor: E,
    audit: &DecisionAudit,
) -> Result<(), RepositoryError>
where
    E: sqlx::PgExecutor<'e>,
{
    let actor = Actor::from_tool_name(
        audit.principal.user_id.clone(),
        audit.principal.agent_id.as_ref(),
        audit.target.tool_name.as_str(),
    );
    let (decision_tag, reason_str, policy_str) = decision_fields(audit);
    let evaluated_rules = serde_json::to_value(VersionedAudit {
        audit,
        detector_version: concat!(env!("CARGO_PKG_VERSION"), "-calibration-1"),
    })
    .unwrap_or_else(|e| {
        tracing::error!(
            error = %e,
            tool_name = %audit.target.tool_name,
            "could not serialise the governance evaluation trace; recording the decision \
             without it"
        );
        serde_json::Value::Null
    });

    let context_id = audit
        .context_id
        .clone()
        .unwrap_or_else(|| ContextId::derived_from_session(&audit.principal.session_id));
    let record = GovernanceDecisionRecord {
        id: &audit.id,
        actor: &actor,
        session_id: Some(&audit.principal.session_id),
        tool_name: audit.target.tool_name.as_str(),
        agent_id: audit.principal.agent_id.as_ref(),
        agent_scope: Some(audit.principal.agent_scope),
        decision: decision_tag,
        policy: &policy_str,
        reason: &reason_str,
        evaluated_rules: &evaluated_rules,
        plugin_id: audit.target.plugin_id.as_ref(),
        act_chain: &audit.act_chain,
        context_id: &context_id,
        task_id: None,
        trace_id: audit.trace_id.as_ref(),
        client_id: audit.principal.client_id.as_ref(),
        tool_use_id: audit.target.tool_use_id.as_ref(),
    };

    insert_governance_decision(executor, &record).await
}
