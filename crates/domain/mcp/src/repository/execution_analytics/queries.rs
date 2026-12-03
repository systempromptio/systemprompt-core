//! The reads of [`ToolExecutionAnalyticsRepository`]: aggregate, series and
//! page over `mcp_tool_executions`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_database::DbPool;
use systemprompt_identifiers::{
    AiToolCallId, ContextId, McpExecutionId, McpServerId, McpToolName, SessionId, TraceId, UserId,
};
use systemprompt_models::analytics::TimeBucket;
use systemprompt_models::mcp::McpToolExecutionStatus;
use systemprompt_traits::RepositoryError;

use super::{
    ToolExecutionAggregate, ToolExecutionAnalyticsRepository, ToolExecutionDimension,
    ToolExecutionFilter, ToolExecutionRow, ToolExecutionSeriesPoint,
};

const FAILED_TAGS: [&str; 2] = [
    McpToolExecutionStatus::Failed.as_str(),
    McpToolExecutionStatus::Timeout.as_str(),
];

fn status_tags(filter: &ToolExecutionFilter) -> Option<Vec<&'static str>> {
    filter
        .statuses
        .as_ref()
        .map(|statuses| statuses.iter().map(|s| s.as_str()).collect())
}

impl ToolExecutionAnalyticsRepository {
    pub fn new(db: &DbPool) -> Self {
        Self { pool: db.pool() }
    }

    pub async fn totals(
        &self,
        filter: &ToolExecutionFilter,
    ) -> Result<ToolExecutionAggregate, RepositoryError> {
        Ok(self
            .aggregate(filter, None, None, 1)
            .await?
            .into_iter()
            .next()
            .unwrap_or_default())
    }

    pub async fn aggregate(
        &self,
        filter: &ToolExecutionFilter,
        by: Option<ToolExecutionDimension>,
        then_by: Option<ToolExecutionDimension>,
        limit: i64,
    ) -> Result<Vec<ToolExecutionAggregate>, RepositoryError> {
        let statuses = status_tags(filter);
        sqlx::query_as!(
            ToolExecutionAggregate,
            r#"
            SELECT
                CASE $10::text WHEN 'server' THEN e.server_name WHEN 'tool' THEN e.tool_name
                    WHEN 'user' THEN e.user_id WHEN 'status' THEN e.status
                    WHEN 'session' THEN COALESCE(e.session_id, '')
                    WHEN 'context' THEN COALESCE(e.context_id, '') WHEN 'source' THEN e.source
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM e.started_at)::int::text ELSE ''
                END AS "key!",
                CASE $11::text WHEN 'server' THEN e.server_name WHEN 'tool' THEN e.tool_name
                    WHEN 'user' THEN e.user_id WHEN 'status' THEN e.status
                    WHEN 'session' THEN COALESCE(e.session_id, '')
                    WHEN 'context' THEN COALESCE(e.context_id, '') WHEN 'source' THEN e.source
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM e.started_at)::int::text ELSE ''
                END AS "sub_key!",
                COUNT(*)::bigint AS "executions!",
                COUNT(*) FILTER (WHERE e.status = $13)::bigint AS "succeeded!",
                COUNT(*) FILTER (WHERE e.status = ANY($14::text[]))::bigint AS "failed!",
                COUNT(*) FILTER (WHERE e.status = $15)::bigint AS "pending!",
                COUNT(DISTINCT e.user_id)::bigint AS "distinct_users!",
                COUNT(DISTINCT e.tool_name)::bigint AS "distinct_tools!",
                COUNT(DISTINCT e.server_name)::bigint AS "distinct_servers!",
                AVG(e.execution_time_ms)::float8 AS avg_ms,
                (percentile_cont(0.5) WITHIN GROUP (ORDER BY e.execution_time_ms))::float8 AS p50_ms,
                (percentile_cont(0.95) WITHIN GROUP (ORDER BY e.execution_time_ms))::float8 AS p95_ms,
                MAX(e.execution_time_ms) AS max_ms,
                MIN(e.started_at) AS first_at,
                MAX(e.started_at) AS last_at
            FROM mcp_tool_executions e
            WHERE ($1::timestamptz IS NULL OR e.started_at >= $1)
              AND ($2::timestamptz IS NULL OR e.started_at < $2)
              AND ($3::text[] IS NULL OR e.user_id = ANY($3))
              AND ($4::text IS NULL OR e.server_name = $4) AND ($5::text IS NULL OR e.tool_name = $5)
              AND ($6::text[] IS NULL OR e.status = ANY($6)) AND ($7::text IS NULL OR e.session_id = $7)
              AND ($8::text IS NULL OR e.context_id = $8) AND ($9::text IS NULL OR e.trace_id = $9)
            GROUP BY 1, 2
            ORDER BY COUNT(*) DESC, 1, 2
            LIMIT $12
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.server_name.as_ref() as _,
            filter.tool_name.as_ref() as _,
            statuses.as_deref() as _,
            filter.session_id.as_ref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            by.map(ToolExecutionDimension::as_str),
            then_by.map(ToolExecutionDimension::as_str),
            limit,
            McpToolExecutionStatus::Success.as_str(),
            &FAILED_TAGS[..] as _,
            McpToolExecutionStatus::Pending.as_str()
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn series(
        &self,
        filter: &ToolExecutionFilter,
        bucket: TimeBucket,
        by: Option<ToolExecutionDimension>,
    ) -> Result<Vec<ToolExecutionSeriesPoint>, RepositoryError> {
        let statuses = status_tags(filter);
        sqlx::query_as!(
            ToolExecutionSeriesPoint,
            r#"
            WITH spine AS (
                SELECT generate_series(
                    date_trunc($10::text, $1::timestamptz),
                    date_trunc($10::text, COALESCE($2::timestamptz, now())),
                    ('1 ' || $10::text)::interval
                ) AS bucket_start
                WHERE $1::timestamptz IS NOT NULL
            ),
            agg AS (
                SELECT
                    date_trunc($10::text, e.started_at) AS bucket_start,
                    CASE $11::text WHEN 'server' THEN e.server_name WHEN 'tool' THEN e.tool_name
                    WHEN 'user' THEN e.user_id WHEN 'status' THEN e.status
                    WHEN 'session' THEN COALESCE(e.session_id, '')
                    WHEN 'context' THEN COALESCE(e.context_id, '') WHEN 'source' THEN e.source
                    WHEN 'hour_of_day' THEN EXTRACT(HOUR FROM e.started_at)::int::text ELSE ''
                END AS key,
                    COUNT(*) AS executions,
                    COUNT(*) FILTER (WHERE e.status = $12) AS succeeded,
                    COUNT(*) FILTER (WHERE e.status = ANY($13::text[])) AS failed,
                    COUNT(DISTINCT e.user_id) AS distinct_users
                FROM mcp_tool_executions e
                WHERE ($1::timestamptz IS NULL OR e.started_at >= $1)
              AND ($2::timestamptz IS NULL OR e.started_at < $2)
              AND ($3::text[] IS NULL OR e.user_id = ANY($3))
              AND ($4::text IS NULL OR e.server_name = $4) AND ($5::text IS NULL OR e.tool_name = $5)
              AND ($6::text[] IS NULL OR e.status = ANY($6)) AND ($7::text IS NULL OR e.session_id = $7)
              AND ($8::text IS NULL OR e.context_id = $8) AND ($9::text IS NULL OR e.trace_id = $9)
                GROUP BY 1, 2
            )
            SELECT
                COALESCE(a.bucket_start, s.bucket_start) AS "bucket_start!",
                COALESCE(a.key, '') AS "key!",
                COALESCE(a.executions, 0)::bigint AS "executions!",
                COALESCE(a.succeeded, 0)::bigint AS "succeeded!",
                COALESCE(a.failed, 0)::bigint AS "failed!",
                COALESCE(a.distinct_users, 0)::bigint AS "distinct_users!"
            FROM agg a
            FULL JOIN spine s ON s.bucket_start = a.bucket_start
            ORDER BY 1, 2
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.server_name.as_ref() as _,
            filter.tool_name.as_ref() as _,
            statuses.as_deref() as _,
            filter.session_id.as_ref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            bucket.as_str(),
            by.map(ToolExecutionDimension::as_str),
            McpToolExecutionStatus::Success.as_str(),
            &FAILED_TAGS[..] as _
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }

    pub async fn list(
        &self,
        filter: &ToolExecutionFilter,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<ToolExecutionRow>, RepositoryError> {
        let statuses = status_tags(filter);
        sqlx::query_as!(
            ToolExecutionRow,
            r#"
            SELECT
                e.mcp_execution_id AS "execution_id: McpExecutionId",
                e.server_name AS "server_name: McpServerId",
                e.tool_name AS "tool_name: McpToolName",
                e.status AS "status: McpToolExecutionStatus",
                e.started_at,
                e.completed_at,
                e.execution_time_ms,
                e.user_id AS "user_id: UserId",
                e.session_id AS "session_id: SessionId",
                e.context_id AS "context_id: ContextId",
                e.trace_id AS "trace_id: TraceId",
                e.ai_tool_call_id AS "ai_tool_call_id: AiToolCallId",
                e.source,
                e.error_message
            FROM mcp_tool_executions e
            WHERE ($1::timestamptz IS NULL OR e.started_at >= $1)
              AND ($2::timestamptz IS NULL OR e.started_at < $2)
              AND ($3::text[] IS NULL OR e.user_id = ANY($3))
              AND ($4::text IS NULL OR e.server_name = $4) AND ($5::text IS NULL OR e.tool_name = $5)
              AND ($6::text[] IS NULL OR e.status = ANY($6)) AND ($7::text IS NULL OR e.session_id = $7)
              AND ($8::text IS NULL OR e.context_id = $8) AND ($9::text IS NULL OR e.trace_id = $9)
            ORDER BY e.started_at DESC, e.mcp_execution_id DESC
            LIMIT $10 OFFSET $11
            "#,
            filter.since,
            filter.until,
            filter.user_ids.as_deref() as _,
            filter.server_name.as_ref() as _,
            filter.tool_name.as_ref() as _,
            statuses.as_deref() as _,
            filter.session_id.as_ref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            limit,
            offset
        )
        .fetch_all(self.pool.as_ref())
        .await
        .map_err(Into::into)
    }
}
