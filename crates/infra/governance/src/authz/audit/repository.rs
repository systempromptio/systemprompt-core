//! `governance_decisions` insert primitive, the warn-mode read side and one
//! user's own decisions.
//!
//! Single canonical writer for the table. Both the extension's
//! `POST /govern/authz` handler (for resolved decisions) and core's
//! [`DbAuditSink`](super::DbAuditSink) (for webhook-fault, default-deny, and
//! unrestricted-allow decisions) call this repository so there is exactly one
//! SQL statement that knows the column layout. [`insert_governance_decision`]
//! takes any executor, so a caller whose decision must commit or roll back
//! with its own writes (the account merge) records it inside its transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::{PgExecutor, PgPool};
use systemprompt_identifiers::{
    Actor, AgentId, ClientId, ContextId, GovernanceDecisionId, PluginId, SessionId, TaskId,
    ToolUseId, TraceId, UserId,
};
use systemprompt_models::audit_spans::{DynAuditSpanSink, GovernanceSpanRecord};
use systemprompt_models::errors::RepositoryError;
use systemprompt_provider_contracts::governance::PROMPT_TARGET_NAME;

use crate::authz::types::DecisionTag;
use crate::policy::AccessScope;

pub const AUDIT_WRITE_FAILED_TOTAL: &str = "governance_audit_write_failed_total";

#[derive(Debug)]
pub struct GovernanceDecisionRecord<'a> {
    pub id: &'a str,
    pub actor: &'a Actor,
    pub session_id: Option<&'a SessionId>,
    pub tool_name: &'a str,
    pub agent_id: Option<&'a AgentId>,
    pub agent_scope: Option<AccessScope>,
    pub decision: DecisionTag,
    pub policy: &'a str,
    pub reason: &'a str,
    // JSON: governance audit blob — typed `DecisionAudit` on the writing side;
    // payload shape is documented in CHANGELOG and rendered by the dashboard.
    pub evaluated_rules: &'a serde_json::Value,
    pub plugin_id: Option<&'a PluginId>,
    pub act_chain: &'a [Actor],
    pub context_id: &'a ContextId,
    pub task_id: Option<&'a TaskId>,
    pub trace_id: Option<&'a TraceId>,
    pub client_id: Option<&'a ClientId>,
    pub tool_use_id: Option<&'a ToolUseId>,
}

#[derive(Debug, Clone)]
pub struct GovernanceDecisionRepository {
    pool: std::sync::Arc<PgPool>,
    spans: Option<DynAuditSpanSink>,
}

impl GovernanceDecisionRepository {
    pub const fn from_pool(pool: std::sync::Arc<PgPool>) -> Self {
        Self { pool, spans: None }
    }

    #[must_use]
    pub fn with_audit_spans(mut self, spans: Option<DynAuditSpanSink>) -> Self {
        self.spans = spans;
        self
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn insert(
        &self,
        record: &GovernanceDecisionRecord<'_>,
    ) -> Result<(), RepositoryError> {
        insert_governance_decision(self.pool.as_ref(), record).await?;
        if let Some(sink) = &self.spans {
            sink.governance(governance_span(record));
        }
        Ok(())
    }
}

pub async fn insert_governance_decision<'e, E>(
    executor: E,
    record: &GovernanceDecisionRecord<'_>,
) -> Result<(), RepositoryError>
where
    E: PgExecutor<'e>,
{
    let actor_kind = record.actor.kind.tag();
    let actor_id = record.actor.kind.actor_id(&record.actor.user_id);
    let act_chain =
        serde_json::to_value(record.act_chain).unwrap_or_else(|_| serde_json::json!([]));
    // Why: `governance_decisions.session_id` is NOT NULL; a decision taken
    // outside any session is stored as the empty string the column has always
    // carried for that case.
    let session_id = record.session_id.map_or("", SessionId::as_str);
    let result = sqlx::query!(
        "INSERT INTO governance_decisions (id, user_id, session_id, tool_name, agent_id, \
         agent_scope, decision, policy, reason, evaluated_rules, plugin_id, actor_kind, actor_id, \
         act_chain, context_id, task_id, trace_id, client_id, tool_use_id) VALUES ($1, $2, $3, \
         $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)",
        record.id,
        record.actor.user_id as _,
        session_id,
        record.tool_name,
        record.agent_id as _,
        record.agent_scope.map(AccessScope::as_str),
        record.decision as _,
        record.policy,
        record.reason,
        record.evaluated_rules,
        record.plugin_id as _,
        actor_kind as _,
        actor_id,
        act_chain,
        record.context_id as _,
        record.task_id as _,
        record.trace_id as _,
        record.client_id as _,
        record.tool_use_id as _,
    )
    .execute(executor)
    .await;
    if let Err(error) = &result {
        tracing::error!(
            error = %error,
            actor_kind = actor_kind.as_str(),
            actor_id,
            policy = record.policy,
            decision = record.decision.as_str(),
            session_id,
            "governance_decisions insert failed; audit row dropped"
        );
        metrics::counter!(
            AUDIT_WRITE_FAILED_TOTAL,
            "actor_kind" => actor_kind.as_str(),
            "decision" => record.decision.as_str(),
            "policy" => record.policy.to_owned(),
        )
        .increment(1);
    }
    result.map(|_| ()).map_err(RepositoryError::from)
}

fn governance_span(record: &GovernanceDecisionRecord<'_>) -> GovernanceSpanRecord {
    GovernanceSpanRecord {
        id: GovernanceDecisionId::new(record.id),
        request_id: None,
        trace_id: record.trace_id.cloned(),
        decision: record.decision.as_str().to_owned(),
        policy: record.policy.to_owned(),
        reason: record.reason.to_owned(),
        tool_name: record.tool_name.to_owned(),
        tool_use_id: record.tool_use_id.cloned(),
        plugin_id: record.plugin_id.cloned(),
        actor: record.actor.clone(),
        decided_at: chrono::Utc::now(),
    }
}

/// One row of the warn-mode rollup: a policy that fired in `mode: warn` for
/// one tool and one user, with the most recent reason it gave.
#[derive(Debug, Clone)]
pub struct GovernanceWarningRow {
    pub policy: String,
    pub tool_name: String,
    pub user_id: UserId,
    pub count: i64,
    pub first_seen: chrono::DateTime<chrono::Utc>,
    pub last_seen: chrono::DateTime<chrono::Utc>,
    pub example_reason: String,
}

pub async fn list_governance_warnings(
    pool: &PgPool,
    since: Option<chrono::DateTime<chrono::Utc>>,
    limit: i64,
) -> Result<Vec<GovernanceWarningRow>, RepositoryError> {
    sqlx::query_as!(
        GovernanceWarningRow,
        r#"
        SELECT policy AS "policy!", tool_name AS "tool_name!", user_id AS "user_id!: UserId",
               COUNT(*) AS "count!", MIN(created_at) AS "first_seen!",
               MAX(created_at) AS "last_seen!",
               (ARRAY_AGG(reason ORDER BY created_at DESC))[1] AS "example_reason!"
        FROM governance_decisions
        WHERE decision = 'warn' AND ($1::timestamptz IS NULL OR created_at >= $1)
        GROUP BY policy, tool_name, user_id
        ORDER BY COUNT(*) DESC, MAX(created_at) DESC
        LIMIT $2
        "#,
        since,
        limit
    )
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)
}

pub async fn list_trace_ids_with_decision(
    pool: &PgPool,
    decision: &str,
    since: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<Vec<String>, RepositoryError> {
    sqlx::query_scalar!(
        r#"
        SELECT DISTINCT trace_id AS "trace_id!"
        FROM governance_decisions
        WHERE decision = $1 AND trace_id IS NOT NULL
          AND ($2::timestamptz IS NULL OR created_at >= $2)
        "#,
        decision,
        since
    )
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)
}

/// One of a user's own decisions, as `list_user_governance_decisions` reads
/// it: the stored row's flat columns, newest first.
#[derive(Debug, Clone)]
pub struct UserGovernanceDecisionRow {
    pub id: String,
    pub session_id: SessionId,
    pub tool_name: String,
    pub decision: String,
    pub policy: String,
    pub reason: String,
    pub trace_id: Option<TraceId>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

// Why: the user id is the caller's verified identity, never a value from the
// request, so a user reads only the rows recorded for them. Only a governed
// tool call's row is listed: the govern hook writes the call's audit blob
// (it carries `call_id`), which an entity or gateway authz check's row never
// does, and the gateway's own prompt verdict names the prompt, not a tool.
pub async fn list_user_governance_decisions(
    pool: &PgPool,
    user_id: &UserId,
    session_id: Option<&SessionId>,
    before: Option<chrono::DateTime<chrono::Utc>>,
    limit: i64,
) -> Result<Vec<UserGovernanceDecisionRow>, RepositoryError> {
    sqlx::query_as!(
        UserGovernanceDecisionRow,
        r#"
        SELECT id, session_id as "session_id: SessionId", tool_name, decision, policy, reason,
               trace_id as "trace_id: TraceId", created_at
        FROM governance_decisions
        WHERE user_id = $1
          AND ($2::text IS NULL OR session_id = $2)
          AND ($3::timestamptz IS NULL OR created_at < $3)
          AND evaluated_rules ? 'call_id'
          AND tool_name <> $5
        ORDER BY created_at DESC, id DESC
        LIMIT $4
        "#,
        user_id as _,
        session_id as _,
        before,
        limit,
        PROMPT_TARGET_NAME
    )
    .fetch_all(pool)
    .await
    .map_err(RepositoryError::from)
}
