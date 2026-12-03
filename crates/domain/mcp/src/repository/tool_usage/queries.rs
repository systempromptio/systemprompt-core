//! Read-side queries over `mcp_tool_executions`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_identifiers::{
    AiToolCallId, ContextId, McpExecutionId, McpServerId, McpToolName, SessionId, UserId,
};
use systemprompt_models::mcp::{Correlation, ExecutionSource, McpToolExecutionStatus};
use systemprompt_traits::{RepositoryError, ToolExecutionLookup};

use super::ToolUsageRepository;
use crate::error::McpDomainResult;
use crate::models::ToolExecution;

/// The identifying fields of a proximity lookup: which user's call, on which
/// server and tool, as at what moment, and how far back to look.
#[derive(Debug, Clone, Copy)]
pub struct ProximityProbe<'a> {
    pub user_id: &'a UserId,
    pub server_name: &'a McpServerId,
    pub tool_name: &'a McpToolName,
    pub at: DateTime<Utc>,
    pub window_seconds: i64,
}

impl ToolUsageRepository {
    pub async fn find_by_fingerprint(
        &self,
        session_id: &SessionId,
        tool_name: &McpToolName,
        payload_sha256: &str,
        window_seconds: i64,
    ) -> McpDomainResult<Option<McpExecutionId>> {
        let result = sqlx::query_scalar!(
            r#"
            SELECT mcp_execution_id as "mcp_execution_id!"
            FROM mcp_tool_executions
            WHERE session_id = $1
              AND tool_name = $2
              AND payload_sha256 = $3
              AND started_at > NOW() - make_interval(secs => $4::double precision)
            ORDER BY started_at DESC
            LIMIT 1
            "#,
            session_id as _,
            tool_name as _,
            payload_sha256,
            window_seconds as f64
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(result.map(McpExecutionId::new))
    }

    // Why: a client hook attests the call it just saw; the server observed
    // the same call moments earlier under the server's own session. Neither
    // shares a key with the other, so the newest unattested server-observed
    // execution of that tool by that user inside the window is the call.
    pub async fn find_unattested_by_proximity(
        &self,
        probe: &ProximityProbe<'_>,
    ) -> McpDomainResult<Option<McpExecutionId>> {
        let ProximityProbe {
            user_id,
            server_name,
            tool_name,
            at,
            window_seconds,
        } = *probe;
        let result = sqlx::query_scalar!(
            r#"
            SELECT mcp_execution_id as "mcp_execution_id!"
            FROM mcp_tool_executions
            WHERE source IN ('in_process', 'proxy')
              AND ai_tool_call_id IS NULL
              AND user_id = $1
              AND server_name = $2
              AND tool_name = $3
              AND started_at BETWEEN $4::timestamptz - make_interval(secs => $5::double precision)
                                 AND $4::timestamptz
            ORDER BY started_at DESC
            LIMIT 1
            "#,
            user_id as _,
            server_name as _,
            tool_name as _,
            at,
            window_seconds as f64
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(result.map(McpExecutionId::new))
    }

    pub async fn find_by_id(&self, id: &McpExecutionId) -> McpDomainResult<Option<ToolExecution>> {
        self.execution_row(id, None).await
    }

    pub async fn find_visible(
        &self,
        id: &McpExecutionId,
        owner: Option<&UserId>,
    ) -> McpDomainResult<Option<ToolExecution>> {
        self.execution_row(id, owner).await
    }

    async fn execution_row(
        &self,
        id: &McpExecutionId,
        owner: Option<&UserId>,
    ) -> McpDomainResult<Option<ToolExecution>> {
        let row = sqlx::query_as!(
            ExecutionRow,
            r#"SELECT
                mcp_execution_id as "mcp_execution_id!: McpExecutionId",
                tool_name as "tool_name!: McpToolName",
                server_name as "server_name!: McpServerId",
                context_id,
                ai_tool_call_id as "ai_tool_call_id: AiToolCallId",
                user_id as "user_id!: UserId",
                status as "status!: McpToolExecutionStatus",
                input as "input!",
                output,
                error_message,
                execution_time_ms,
                started_at as "started_at!",
                completed_at,
                source as "source!",
                correlation as "correlation!"
            FROM mcp_tool_executions
            WHERE mcp_execution_id = $1 AND ($2::text IS NULL OR user_id = $2)"#,
            id as _,
            owner as _
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(row.map(ExecutionRow::into_execution))
    }

    pub async fn list_by_ai_call_ids(
        &self,
        ai_tool_call_ids: &[AiToolCallId],
    ) -> McpDomainResult<Vec<ToolExecution>> {
        let rows = sqlx::query_as!(
            ExecutionRow,
            r#"SELECT
                mcp_execution_id as "mcp_execution_id!: McpExecutionId",
                tool_name as "tool_name!: McpToolName",
                server_name as "server_name!: McpServerId",
                context_id,
                ai_tool_call_id as "ai_tool_call_id: AiToolCallId",
                user_id as "user_id!: UserId",
                status as "status!: McpToolExecutionStatus",
                input as "input!",
                output,
                error_message,
                execution_time_ms,
                started_at as "started_at!",
                completed_at,
                source as "source!",
                correlation as "correlation!"
            FROM mcp_tool_executions
            WHERE ai_tool_call_id = ANY($1)
            ORDER BY started_at"#,
            ai_tool_call_ids as _
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(ExecutionRow::into_execution).collect())
    }

    pub async fn find_by_ai_call_id(
        &self,
        ai_tool_call_id: &AiToolCallId,
    ) -> McpDomainResult<Option<McpExecutionId>> {
        let result = sqlx::query_scalar!(
            r#"SELECT mcp_execution_id as "mcp_execution_id!" FROM mcp_tool_executions WHERE ai_tool_call_id = $1"#,
            ai_tool_call_id as _
        )
        .fetch_optional(&*self.pool)
        .await?;
        Ok(result.map(McpExecutionId::new))
    }
}

#[async_trait]
impl ToolExecutionLookup for ToolUsageRepository {
    async fn execution_exists(&self, id: &McpExecutionId) -> Result<bool, RepositoryError> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM mcp_tool_executions WHERE mcp_execution_id = $1) as "exists!""#,
            id as _
        )
        .fetch_one(&*self.pool)
        .await
        .map_err(RepositoryError::from)
    }

    async fn contexts_with_executions(
        &self,
        contexts: &[ContextId],
    ) -> Result<HashSet<ContextId>, RepositoryError> {
        if contexts.is_empty() {
            return Ok(HashSet::new());
        }
        let rows = sqlx::query_scalar!(
            r#"SELECT DISTINCT context_id as "context_id!" FROM mcp_tool_executions WHERE context_id = ANY($1)"#,
            contexts as _
        )
        .fetch_all(&*self.pool)
        .await?;
        let referenced: HashSet<String> = rows.into_iter().collect();
        Ok(contexts
            .iter()
            .filter(|id| referenced.contains(id.as_str()))
            .cloned()
            .collect())
    }
}

struct ExecutionRow {
    mcp_execution_id: McpExecutionId,
    tool_name: McpToolName,
    server_name: McpServerId,
    context_id: Option<String>,
    ai_tool_call_id: Option<AiToolCallId>,
    user_id: UserId,
    status: McpToolExecutionStatus,
    input: String,
    output: Option<String>,
    error_message: Option<String>,
    execution_time_ms: Option<i32>,
    started_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    source: String,
    correlation: String,
}

impl ExecutionRow {
    fn into_execution(self) -> ToolExecution {
        let r = self;
        ToolExecution {
            mcp_execution_id: r.mcp_execution_id,
            tool_name: r.tool_name,
            server_name: r.server_name,
            context_id: r.context_id.and_then(|s| {
                ContextId::try_new(&s)
                    .map_err(|e| {
                        tracing::warn!(error = %e, raw = %s, "Skipping non-UUID context_id from mcp_tool_executions row");
                        e
                    })
                    .ok()
            }),
            ai_tool_call_id: r.ai_tool_call_id,
            user_id: r.user_id,
            status: r.status,
            input: r.input,
            output: r.output,
            error_message: r.error_message,
            execution_time_ms: r.execution_time_ms,
            started_at: r.started_at,
            completed_at: r.completed_at,
            source: ExecutionSource::parse(&r.source).unwrap_or(ExecutionSource::InProcess),
            correlation: Correlation::parse(&r.correlation).unwrap_or(Correlation::Exact),
        }
    }
}
