//! [`AgentRunRow`]: one `agent_runs` row as decoded, and the reads
//! that return it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{
    AgentRunId, ApiKeyId, ContextId, HostSessionId, SessionId, TaskId, UserId,
};

use super::AgentRunRepository;
use crate::error::AgentRunsResult;
use crate::outcome::{ErrorClass, RunStatus};

/// One `agent_runs` row. `status` and `error_class` decode as
/// [`RunStatus`] and [`ErrorClass`]; `host` stays its column text and
/// [`crate::HostKind`] parses it.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct AgentRunRow {
    pub id: AgentRunId,
    pub origin_kind: String,
    pub origin_id: String,
    pub user_id: UserId,
    pub host: String,
    pub status: RunStatus,
    // JSON: the stored `RunRequest`, decoded by the claim path.
    pub request: serde_json::Value,
    pub attempt: i32,
    pub not_before: Option<DateTime<Utc>>,
    pub claimed_by: Option<String>,
    pub lease_until: Option<DateTime<Utc>>,
    pub claimed_at: Option<DateTime<Utc>>,
    pub run_dir: Option<String>,
    pub gateway_session_id: Option<SessionId>,
    pub api_key_id: Option<ApiKeyId>,
    pub host_session_id: Option<HostSessionId>,
    pub pid: Option<i32>,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub duration_ms: Option<i64>,
    pub error_class: Option<ErrorClass>,
    pub turns: Option<i32>,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cost_microdollars: Option<i64>,
    // JSON: the host's structured answer.
    pub structured_output: Option<serde_json::Value>,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    // JSON: the workspace diff summary.
    pub diff_summary: Option<serde_json::Value>,
    pub harness_digest: Option<String>,
    pub cancel_requested_at: Option<DateTime<Utc>>,
    pub workspace_path: Option<String>,
    pub after_hook_at: Option<DateTime<Utc>>,
    pub task_id: Option<TaskId>,
    pub context_id: Option<ContextId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl AgentRunRepository {
    pub async fn find_run(&self, id: &AgentRunId) -> AgentRunsResult<Option<AgentRunRow>> {
        self.run_row(id, None).await
    }

    pub async fn find_owned_run(
        &self,
        id: &AgentRunId,
        owner: &UserId,
    ) -> AgentRunsResult<Option<AgentRunRow>> {
        self.run_row(id, Some(owner)).await
    }

    async fn run_row(
        &self,
        id: &AgentRunId,
        owner: Option<&UserId>,
    ) -> AgentRunsResult<Option<AgentRunRow>> {
        let row = sqlx::query_as!(
            AgentRunRow,
            r#"
            SELECT id AS "id: AgentRunId", origin_kind, origin_id,
                   user_id AS "user_id: UserId", host, status AS "status: RunStatus", request, attempt,
                   not_before, claimed_by, lease_until, claimed_at, run_dir,
                   gateway_session_id AS "gateway_session_id: SessionId",
                   api_key_id AS "api_key_id: ApiKeyId",
                   host_session_id AS "host_session_id: HostSessionId",
                   pid, started_at, finished_at, duration_ms,
                   error_class AS "error_class: ErrorClass", turns,
                   input_tokens, output_tokens, cost_microdollars, structured_output,
                   exit_code, error, diff_summary, harness_digest, cancel_requested_at,
                   workspace_path, after_hook_at,
                   task_id AS "task_id: TaskId", context_id AS "context_id: ContextId",
                   created_at, updated_at
            FROM agent_runs
            WHERE id = $1 AND ($2::text IS NULL OR user_id = $2)
            "#,
            id as _,
            owner as _,
        )
        .fetch_optional(self.write_pool())
        .await?;
        Ok(row)
    }

    pub async fn list_runs_by_origin(
        &self,
        origin_kind: &str,
        origin_id: &str,
    ) -> AgentRunsResult<Vec<AgentRunRow>> {
        let rows = sqlx::query_as!(
            AgentRunRow,
            r#"
            SELECT id AS "id: AgentRunId", origin_kind, origin_id,
                   user_id AS "user_id: UserId", host, status AS "status: RunStatus", request, attempt,
                   not_before, claimed_by, lease_until, claimed_at, run_dir,
                   gateway_session_id AS "gateway_session_id: SessionId",
                   api_key_id AS "api_key_id: ApiKeyId",
                   host_session_id AS "host_session_id: HostSessionId",
                   pid, started_at, finished_at, duration_ms,
                   error_class AS "error_class: ErrorClass", turns,
                   input_tokens, output_tokens, cost_microdollars, structured_output,
                   exit_code, error, diff_summary, harness_digest, cancel_requested_at,
                   workspace_path, after_hook_at,
                   task_id AS "task_id: TaskId", context_id AS "context_id: ContextId",
                   created_at, updated_at
            FROM agent_runs
            WHERE origin_kind = $1 AND origin_id = $2
            ORDER BY created_at
            "#,
            origin_kind,
            origin_id,
        )
        .fetch_all(self.write_pool())
        .await?;
        Ok(rows)
    }
}
