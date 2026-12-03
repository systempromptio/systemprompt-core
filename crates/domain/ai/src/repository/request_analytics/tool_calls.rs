//! Tool-call counts over the requests one [`AiRequestFilter`] covers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::McpToolName;
use systemprompt_traits::RepositoryError;

use super::{AiRequestAnalyticsRepository, AiRequestFilter, FilterBinds};

/// How often one tool was asked for, and by how many requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallCount {
    pub tool_name: McpToolName,
    pub calls: i64,
    pub requests: i64,
}

impl AiRequestAnalyticsRepository {
    pub async fn tool_call_counts(
        &self,
        filter: &AiRequestFilter,
        limit: i64,
    ) -> Result<Vec<ToolCallCount>, RepositoryError> {
        let b = FilterBinds::of(filter);
        sqlx::query_as!(
            ToolCallCount,
            r#"
            SELECT t.tool_name AS "tool_name!: McpToolName",
                   COUNT(*)::bigint AS "calls!",
                   COUNT(DISTINCT t.request_id)::bigint AS "requests!"
            FROM ai_request_tool_calls t
            JOIN ai_requests r ON r.id = t.request_id
            WHERE ($1::timestamptz IS NULL OR r.created_at >= $1)
              AND ($2::timestamptz IS NULL OR r.created_at < $2)
              AND ($3::text[] IS NULL OR r.user_id = ANY($3))
              AND (NOT $4::bool OR r.traffic = 'production')
              AND ($5::text IS NULL OR r.session_id = $5 OR r.client_session_id = $5)
              AND ($6::text IS NULL OR r.context_id = $6) AND ($7::text IS NULL OR r.trace_id = $7)
              AND ($8::text[] IS NULL OR r.status = ANY($8)) AND ($9::text IS NULL OR r.actor_kind = $9)
              AND ($10::text IS NULL OR r.actor_id = $10) AND ($11::text IS NULL OR r.actor_kind <> $11)
              AND ($12::text IS NULL OR r.model = $12) AND ($13::text IS NULL OR r.provider = $13)
            GROUP BY t.tool_name
            ORDER BY COUNT(*) DESC, t.tool_name
            LIMIT $14
            "#,
            b.since,
            b.until,
            b.user_ids as _,
            b.production_only,
            b.session_id as _,
            b.context_id as _,
            b.trace_id as _,
            b.statuses.as_deref() as _,
            b.actor_kind,
            b.actor_id,
            b.exclude_actor_kind,
            b.model,
            b.provider,
            limit
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }
}
