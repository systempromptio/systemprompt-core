//! [`ToolExecutionAnalyticsRepository`]: the composable read side over
//! `mcp_tool_executions` that dashboards and reports build on.
//!
//! Every read takes one [`ToolExecutionFilter`] (window over `started_at`,
//! users, server, tool, status, session, context, trace) and answers one
//! shape: an aggregate grouped by up to two [`ToolExecutionDimension`]s, a
//! time series, or a page of rows. A caller that scopes by its own tables
//! resolves the member set first and passes it as `user_ids`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{
    AiToolCallId, ContextId, McpExecutionId, SessionId, TraceId, UserId,
};
use systemprompt_models::analytics::TimeBucket;
use systemprompt_models::mcp::McpToolExecutionStatus;
use systemprompt_traits::RepositoryError;

#[must_use]
#[derive(Debug, Clone)]
pub struct ToolExecutionAnalyticsRepository {
    pool: Arc<PgPool>,
}

/// The `mcp_tool_executions` rows one read covers; every `None` is
/// unconstrained.
#[derive(Debug, Clone, Default)]
pub struct ToolExecutionFilter {
    pub since: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    pub user_ids: Option<Vec<UserId>>,
    pub server_name: Option<String>,
    pub tool_name: Option<String>,
    pub statuses: Option<Vec<McpToolExecutionStatus>>,
    pub session_id: Option<SessionId>,
    pub context_id: Option<ContextId>,
    pub trace_id: Option<TraceId>,
}

/// A column an aggregate or series groups executions by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolExecutionDimension {
    Server,
    Tool,
    User,
    Status,
    Session,
    Context,
    Source,
    HourOfDay,
}

impl ToolExecutionDimension {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Server => "server",
            Self::Tool => "tool",
            Self::User => "user",
            Self::Status => "status",
            Self::Session => "session",
            Self::Context => "context",
            Self::Source => "source",
            Self::HourOfDay => "hour_of_day",
        }
    }
}

/// One group of an aggregate; `failed` counts failures and timeouts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToolExecutionAggregate {
    pub key: String,
    pub sub_key: String,
    pub executions: i64,
    pub succeeded: i64,
    pub failed: i64,
    pub pending: i64,
    pub distinct_users: i64,
    pub distinct_tools: i64,
    pub distinct_servers: i64,
    pub avg_ms: Option<f64>,
    pub p50_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub max_ms: Option<i32>,
    pub first_at: Option<DateTime<Utc>>,
    pub last_at: Option<DateTime<Utc>>,
}

/// One point of a series; a bucket in a bounded window with no executions
/// is present with zero counts and an empty key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolExecutionSeriesPoint {
    pub bucket_start: DateTime<Utc>,
    pub key: String,
    pub executions: i64,
    pub succeeded: i64,
    pub failed: i64,
    pub distinct_users: i64,
}

/// One execution as a list or detail view reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolExecutionRow {
    pub execution_id: McpExecutionId,
    pub server_name: String,
    pub tool_name: String,
    pub status: McpToolExecutionStatus,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub execution_time_ms: Option<i32>,
    pub user_id: UserId,
    pub session_id: Option<SessionId>,
    pub context_id: Option<ContextId>,
    pub trace_id: Option<TraceId>,
    pub ai_tool_call_id: Option<AiToolCallId>,
    pub source: String,
    pub error_message: Option<String>,
}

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
                COUNT(*) FILTER (WHERE e.status = 'success')::bigint AS "succeeded!",
                COUNT(*) FILTER (WHERE e.status IN ('failed', 'timeout'))::bigint AS "failed!",
                COUNT(*) FILTER (WHERE e.status = 'pending')::bigint AS "pending!",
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
            filter.server_name.as_deref(),
            filter.tool_name.as_deref(),
            statuses.as_deref() as _,
            filter.session_id.as_ref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            by.map(ToolExecutionDimension::as_str),
            then_by.map(ToolExecutionDimension::as_str),
            limit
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
                    COUNT(*) FILTER (WHERE e.status = 'success') AS succeeded,
                    COUNT(*) FILTER (WHERE e.status IN ('failed', 'timeout')) AS failed,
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
            filter.server_name.as_deref(),
            filter.tool_name.as_deref(),
            statuses.as_deref() as _,
            filter.session_id.as_ref() as _,
            filter.context_id.as_ref() as _,
            filter.trace_id.as_ref() as _,
            bucket.as_str(),
            by.map(ToolExecutionDimension::as_str)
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
                e.server_name,
                e.tool_name,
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
            filter.server_name.as_deref(),
            filter.tool_name.as_deref(),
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
