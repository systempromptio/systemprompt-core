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
use systemprompt_identifiers::{
    AiToolCallId, ContextId, McpExecutionId, McpServerId, McpToolName, SessionId, TraceId,
    UserId,
};
use systemprompt_models::mcp::McpToolExecutionStatus;

mod queries;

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
    pub server_name: Option<McpServerId>,
    pub tool_name: Option<McpToolName>,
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
    pub server_name: McpServerId,
    pub tool_name: McpToolName,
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
