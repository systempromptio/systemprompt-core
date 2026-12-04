//! Pages, single rows and reference suggestions of
//! [`DecisionAnalyticsRepository`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{
    AgentId, ContextId, GovernanceDecisionId, PluginId, SessionId, ToolUseId, TraceId, UserId,
};
use systemprompt_models::errors::RepositoryError;

use super::{
    DecisionAnalyticsRepository, DecisionFilter, DecisionReferenceSuggestion, DecisionRow,
    decision_tags,
};
use crate::authz::types::DecisionTag;

impl DecisionAnalyticsRepository {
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
