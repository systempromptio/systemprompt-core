//! [`DecisionAnalyticsRepository`]: the composable read side over
//! `governance_decisions` that dashboards, audit views and reports build on.
//!
//! Every read takes one [`DecisionFilter`] and answers one shape: an
//! aggregate grouped by up to two [`DecisionDimension`]s, a time series, a
//! page of rows, one row by id, or reference prefix suggestions. A caller
//! that scopes by its own tables resolves the member set first and passes it
//! as `user_ids`; a join to another member's table (an AI request's session)
//! is two reads, never one statement.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_identifiers::{
    AgentId, ContextId, GovernanceDecisionId, PluginId, SessionId, ToolUseId, TraceId, UserId,
};
use systemprompt_models::analytics::TimeBucket;
use systemprompt_models::errors::RepositoryError;

use crate::authz::types::DecisionTag;

#[derive(Debug, Clone)]
pub struct DecisionAnalyticsRepository {
    pool: Arc<PgPool>,
}

/// The `governance_decisions` rows one read covers; every `None` is
/// unconstrained.
#[derive(Debug, Clone, Default)]
pub struct DecisionFilter {
    pub since: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    pub user_ids: Option<Vec<UserId>>,
    pub session_ids: Option<Vec<SessionId>>,
    pub context_id: Option<ContextId>,
    pub trace_id: Option<TraceId>,
    pub decisions: Option<Vec<DecisionTag>>,
    pub policy: Option<String>,
    pub tool_name: Option<String>,
    pub agent_id: Option<AgentId>,
    pub search: Option<String>,
}

/// A column an aggregate or series groups decisions by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecisionDimension {
    Policy,
    Decision,
    Tool,
    User,
    Agent,
    AgentScope,
    Plugin,
    Session,
    Trace,
    Context,
    HourOfDay,
}

impl DecisionDimension {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Policy => "policy",
            Self::Decision => "decision",
            Self::Tool => "tool",
            Self::User => "user",
            Self::Agent => "agent",
            Self::AgentScope => "agent_scope",
            Self::Plugin => "plugin",
            Self::Session => "session",
            Self::Trace => "trace",
            Self::Context => "context",
            Self::HourOfDay => "hour_of_day",
        }
    }
}

/// One group of an aggregate; `secret_denied` and `scope_denied` are the
/// denials of the `secret_scan` and `agent_scope` policies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DecisionAggregate {
    pub key: String,
    pub sub_key: String,
    pub total: i64,
    pub allowed: i64,
    pub warned: i64,
    pub denied: i64,
    pub pending: i64,
    pub secret_denied: i64,
    pub scope_denied: i64,
    pub distinct_users: i64,
    pub distinct_tools: i64,
    pub distinct_sessions: i64,
    pub first_at: Option<DateTime<Utc>>,
    pub last_at: Option<DateTime<Utc>>,
}

/// One point of a series; a bucket in a bounded window with no decisions is
/// present with zero counts and an empty key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionSeriesPoint {
    pub bucket_start: DateTime<Utc>,
    pub key: String,
    pub total: i64,
    pub allowed: i64,
    pub warned: i64,
    pub denied: i64,
    pub distinct_users: i64,
}

/// One recorded decision.
#[derive(Debug, Clone, PartialEq)]
pub struct DecisionRow {
    pub id: GovernanceDecisionId,
    pub created_at: DateTime<Utc>,
    pub user_id: UserId,
    pub session_id: SessionId,
    pub context_id: ContextId,
    pub trace_id: Option<TraceId>,
    pub tool_name: String,
    pub agent_id: Option<AgentId>,
    pub agent_scope: Option<String>,
    pub plugin_id: Option<PluginId>,
    pub decision: DecisionTag,
    pub policy: String,
    pub reason: String,
    // JSON: the governance audit blob as the engine wrote it (`DecisionAudit`).
    pub evaluated_rules: serde_json::Value,
    pub tool_use_id: Option<ToolUseId>,
    pub actor_kind: String,
    pub actor_id: String,
}

/// A trace or session id that starts with the typed prefix, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionReferenceSuggestion {
    pub is_trace: bool,
    pub reference: String,
    pub last_at: Option<DateTime<Utc>>,
}

fn decision_tags(filter: &DecisionFilter) -> Option<Vec<&'static str>> {
    filter
        .decisions
        .as_ref()
        .map(|tags| tags.iter().map(|tag| tag.as_str()).collect())
}

impl DecisionAnalyticsRepository {
    pub const fn from_pool(pool: Arc<PgPool>) -> Self {
        Self { pool }
    }

    pub async fn totals(
        &self,
        filter: &DecisionFilter,
    ) -> Result<DecisionAggregate, RepositoryError> {
        Ok(self
            .aggregate(filter, None, None, 1)
            .await?
            .into_iter()
            .next()
            .unwrap_or_default())
    }

    pub async fn aggregate(
        &self,
        filter: &DecisionFilter,
        by: Option<DecisionDimension>,
        then_by: Option<DecisionDimension>,
        limit: i64,
    ) -> Result<Vec<DecisionAggregate>, RepositoryError> {
        let decisions = decision_tags(filter);
        sqlx::query_as!(
            DecisionAggregate,
            r#"
            SELECT
                CASE $12::text WHEN 'policy' THEN g.policy WHEN 'decision' THEN g.decision
                    WHEN 'tool' THEN g.tool_name WHEN 'user' THEN g.user_id
                    WHEN 'agent' THEN COALESCE(g.agent_id, '')
                    WHEN 'agent_scope' THEN COALESCE(g.agent_scope, '')
                    WHEN 'plugin' THEN COALESCE(g.plugin_id, '') WHEN 'session' THEN g.session_id
                    WHEN 'trace' THEN COALESCE(g.trace_id, '') WHEN 'context' THEN g.context_id
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM g.created_at)::int::text ELSE ''
                END AS "key!",
                CASE $13::text WHEN 'policy' THEN g.policy WHEN 'decision' THEN g.decision
                    WHEN 'tool' THEN g.tool_name WHEN 'user' THEN g.user_id
                    WHEN 'agent' THEN COALESCE(g.agent_id, '')
                    WHEN 'agent_scope' THEN COALESCE(g.agent_scope, '')
                    WHEN 'plugin' THEN COALESCE(g.plugin_id, '') WHEN 'session' THEN g.session_id
                    WHEN 'trace' THEN COALESCE(g.trace_id, '') WHEN 'context' THEN g.context_id
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM g.created_at)::int::text ELSE ''
                END AS "sub_key!",
                COUNT(*)::bigint AS "total!",
                COUNT(*) FILTER (WHERE g.decision = 'allow')::bigint AS "allowed!",
                COUNT(*) FILTER (WHERE g.decision = 'warn')::bigint AS "warned!",
                COUNT(*) FILTER (WHERE g.decision = 'deny')::bigint AS "denied!",
                COUNT(*) FILTER (WHERE g.decision = 'pending')::bigint AS "pending!",
                COUNT(*) FILTER (WHERE g.decision = 'deny' AND g.policy = 'secret_scan')::bigint AS "secret_denied!",
                COUNT(*) FILTER (WHERE g.decision = 'deny' AND g.policy = 'agent_scope')::bigint AS "scope_denied!",
                COUNT(DISTINCT g.user_id)::bigint AS "distinct_users!",
                COUNT(DISTINCT g.tool_name)::bigint AS "distinct_tools!",
                COUNT(DISTINCT g.session_id)::bigint AS "distinct_sessions!",
                MIN(g.created_at) AS first_at,
                MAX(g.created_at) AS last_at
            FROM governance_decisions g
            WHERE ($1::timestamptz IS NULL OR g.created_at >= $1)
              AND ($2::timestamptz IS NULL OR g.created_at < $2)
              AND ($3::text[] IS NULL OR g.user_id = ANY($3))
              AND ($4::text[] IS NULL OR g.session_id = ANY($4))
              AND ($5::text IS NULL OR g.context_id = $5) AND ($6::text IS NULL OR g.trace_id = $6)
              AND ($7::text[] IS NULL OR g.decision = ANY($7)) AND ($8::text IS NULL OR g.policy = $8)
              AND ($9::text IS NULL OR g.tool_name = $9) AND ($10::text IS NULL OR g.agent_id = $10)
              AND ($11::text IS NULL OR g.tool_name ILIKE '%' || $11 || '%'
                   OR g.user_id ILIKE '%' || $11 || '%' OR g.reason ILIKE '%' || $11 || '%')
            GROUP BY 1, 2
            ORDER BY COUNT(*) DESC, 1, 2
            LIMIT $14
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.session_ids.as_deref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            decisions.as_deref() as _,
            filter.policy.as_deref(),
            filter.tool_name.as_deref(),
            filter.agent_id.as_ref() as _,
            filter.search.as_deref(),
            by.map(DecisionDimension::as_str),
            then_by.map(DecisionDimension::as_str),
            limit
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn series(
        &self,
        filter: &DecisionFilter,
        bucket: TimeBucket,
        by: Option<DecisionDimension>,
    ) -> Result<Vec<DecisionSeriesPoint>, RepositoryError> {
        let decisions = decision_tags(filter);
        sqlx::query_as!(
            DecisionSeriesPoint,
            r#"
            WITH spine AS (
                SELECT generate_series(
                    date_trunc($12::text, $1::timestamptz),
                    date_trunc($12::text, COALESCE($2::timestamptz, now())),
                    ('1 ' || $12::text)::interval
                ) AS bucket_start
                WHERE $1::timestamptz IS NOT NULL
            ),
            agg AS (
                SELECT
                    date_trunc($12::text, g.created_at) AS bucket_start,
                    CASE $13::text WHEN 'policy' THEN g.policy WHEN 'decision' THEN g.decision
                    WHEN 'tool' THEN g.tool_name WHEN 'user' THEN g.user_id
                    WHEN 'agent' THEN COALESCE(g.agent_id, '')
                    WHEN 'agent_scope' THEN COALESCE(g.agent_scope, '')
                    WHEN 'plugin' THEN COALESCE(g.plugin_id, '') WHEN 'session' THEN g.session_id
                    WHEN 'trace' THEN COALESCE(g.trace_id, '') WHEN 'context' THEN g.context_id
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM g.created_at)::int::text ELSE ''
                END AS key,
                    COUNT(*) AS total,
                    COUNT(*) FILTER (WHERE g.decision = 'allow') AS allowed,
                    COUNT(*) FILTER (WHERE g.decision = 'warn') AS warned,
                    COUNT(*) FILTER (WHERE g.decision = 'deny') AS denied,
                    COUNT(DISTINCT g.user_id) AS distinct_users
                FROM governance_decisions g
                WHERE ($1::timestamptz IS NULL OR g.created_at >= $1)
              AND ($2::timestamptz IS NULL OR g.created_at < $2)
              AND ($3::text[] IS NULL OR g.user_id = ANY($3))
              AND ($4::text[] IS NULL OR g.session_id = ANY($4))
              AND ($5::text IS NULL OR g.context_id = $5) AND ($6::text IS NULL OR g.trace_id = $6)
              AND ($7::text[] IS NULL OR g.decision = ANY($7)) AND ($8::text IS NULL OR g.policy = $8)
              AND ($9::text IS NULL OR g.tool_name = $9) AND ($10::text IS NULL OR g.agent_id = $10)
              AND ($11::text IS NULL OR g.tool_name ILIKE '%' || $11 || '%'
                   OR g.user_id ILIKE '%' || $11 || '%' OR g.reason ILIKE '%' || $11 || '%')
                GROUP BY 1, 2
            )
            SELECT
                COALESCE(a.bucket_start, s.bucket_start) AS "bucket_start!",
                COALESCE(a.key, '') AS "key!",
                COALESCE(a.total, 0)::bigint AS "total!",
                COALESCE(a.allowed, 0)::bigint AS "allowed!",
                COALESCE(a.warned, 0)::bigint AS "warned!",
                COALESCE(a.denied, 0)::bigint AS "denied!",
                COALESCE(a.distinct_users, 0)::bigint AS "distinct_users!"
            FROM agg a
            FULL JOIN spine s ON s.bucket_start = a.bucket_start
            ORDER BY 1, 2
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.session_ids.as_deref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            decisions.as_deref() as _,
            filter.policy.as_deref(),
            filter.tool_name.as_deref(),
            filter.agent_id.as_ref() as _,
            filter.search.as_deref(),
            bucket.as_str(),
            by.map(DecisionDimension::as_str)
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn list(
        &self,
        filter: &DecisionFilter,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<DecisionRow>, RepositoryError> {
        let decisions = decision_tags(filter);
        sqlx::query_as!(
            DecisionRow,
            r#"
            SELECT
                g.id AS "id: GovernanceDecisionId",
                g.created_at,
                g.user_id AS "user_id: UserId",
                g.session_id AS "session_id: SessionId",
                g.context_id AS "context_id: ContextId",
                g.trace_id AS "trace_id: TraceId",
                g.tool_name,
                g.agent_id AS "agent_id: AgentId",
                g.agent_scope,
                g.plugin_id AS "plugin_id: PluginId",
                g.decision AS "decision: DecisionTag",
                g.policy,
                g.reason,
                COALESCE(g.evaluated_rules, '[]'::jsonb) AS "evaluated_rules!",
                g.tool_use_id AS "tool_use_id: ToolUseId",
                g.actor_kind,
                g.actor_id
            FROM governance_decisions g
            WHERE ($1::timestamptz IS NULL OR g.created_at >= $1)
              AND ($2::timestamptz IS NULL OR g.created_at < $2)
              AND ($3::text[] IS NULL OR g.user_id = ANY($3))
              AND ($4::text[] IS NULL OR g.session_id = ANY($4))
              AND ($5::text IS NULL OR g.context_id = $5) AND ($6::text IS NULL OR g.trace_id = $6)
              AND ($7::text[] IS NULL OR g.decision = ANY($7)) AND ($8::text IS NULL OR g.policy = $8)
              AND ($9::text IS NULL OR g.tool_name = $9) AND ($10::text IS NULL OR g.agent_id = $10)
              AND ($11::text IS NULL OR g.tool_name ILIKE '%' || $11 || '%'
                   OR g.user_id ILIKE '%' || $11 || '%' OR g.reason ILIKE '%' || $11 || '%')
            ORDER BY g.created_at DESC, g.id DESC
            LIMIT $12 OFFSET $13
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.session_ids.as_deref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            decisions.as_deref() as _,
            filter.policy.as_deref(),
            filter.tool_name.as_deref(),
            filter.agent_id.as_ref() as _,
            filter.search.as_deref(),
            limit,
            offset
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn find(
        &self,
        id: &GovernanceDecisionId,
    ) -> Result<Option<DecisionRow>, RepositoryError> {
        sqlx::query_as!(
            DecisionRow,
            r#"
            SELECT
                g.id AS "id: GovernanceDecisionId",
                g.created_at,
                g.user_id AS "user_id: UserId",
                g.session_id AS "session_id: SessionId",
                g.context_id AS "context_id: ContextId",
                g.trace_id AS "trace_id: TraceId",
                g.tool_name,
                g.agent_id AS "agent_id: AgentId",
                g.agent_scope,
                g.plugin_id AS "plugin_id: PluginId",
                g.decision AS "decision: DecisionTag",
                g.policy,
                g.reason,
                COALESCE(g.evaluated_rules, '[]'::jsonb) AS "evaluated_rules!",
                g.tool_use_id AS "tool_use_id: ToolUseId",
                g.actor_kind,
                g.actor_id
            FROM governance_decisions g
            WHERE g.id = $1
            "#,
            id as _
        )
        .fetch_optional(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn suggest_references(
        &self,
        prefix: &str,
        limit: i64,
    ) -> Result<Vec<DecisionReferenceSuggestion>, RepositoryError> {
        let pattern = format!(
            "{}%",
            prefix
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        sqlx::query_as!(
            DecisionReferenceSuggestion,
            r#"
            SELECT t.is_trace AS "is_trace!", t.reference AS "reference!", t.last_at
            FROM (
                SELECT TRUE AS is_trace, g.trace_id AS reference, MAX(g.created_at) AS last_at
                FROM governance_decisions g WHERE g.trace_id LIKE $1 GROUP BY g.trace_id
                UNION ALL
                SELECT FALSE, g.session_id, MAX(g.created_at)
                FROM governance_decisions g WHERE g.session_id LIKE $1 GROUP BY g.session_id
            ) t
            WHERE t.reference IS NOT NULL
            ORDER BY t.last_at DESC NULLS LAST
            LIMIT $2
            "#,
            pattern,
            limit
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }
}
