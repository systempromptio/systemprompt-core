//! Scheduled job pruning MCP sessions older than the retention window,
//! expired external MCP session bindings, and published events older than the
//! replay window.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use std::sync::Arc;
use systemprompt_database::DbPool;
use systemprompt_traits::{Job, JobContext, JobResult, ProviderResult};
use tracing::info;

use crate::repository::{McpEventRepository, McpProxySessionRepository, McpSessionRepository};

const DEFAULT_RETENTION_DAYS: i32 = 7;
const DEFAULT_EVENT_RETENTION_HOURS: i64 = 24;

#[derive(Debug, Clone, Copy)]
struct McpSessionCleanupJob;

#[async_trait]
impl Job for McpSessionCleanupJob {
    fn name(&self) -> &'static str {
        "mcp_session_cleanup"
    }

    fn description(&self) -> &'static str {
        "Expires stale MCP sessions, deletes old closed/expired records (parameter retention_days, default 7), drops expired external session bindings and prunes published events past the replay window (parameter event_retention_hours, default 24)"
    }

    fn schedule(&self) -> &'static str {
        "0 */30 * * * *"
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        let start_time = std::time::Instant::now();

        let db_pool = Arc::clone(ctx.get::<DbPool>()?);

        let repo = McpSessionRepository::new(&db_pool);

        let retention_days = ctx
            .get_parameter_parsed::<i32>("retention_days")?
            .unwrap_or(DEFAULT_RETENTION_DAYS);

        let expired = repo
            .cleanup_expired()
            .await
            .map_err(|e| systemprompt_provider_contracts::ProviderError::Internal(Box::new(e)))?;
        let deleted = repo
            .delete_stale(retention_days)
            .await
            .map_err(|e| systemprompt_provider_contracts::ProviderError::Internal(Box::new(e)))?;

        let external = McpProxySessionRepository::new(&db_pool)
            .cleanup_expired()
            .await
            .map_err(|e| systemprompt_provider_contracts::ProviderError::Internal(Box::new(e)))?;

        let event_retention_hours = ctx
            .get_parameter_parsed::<i64>("event_retention_hours")?
            .unwrap_or(DEFAULT_EVENT_RETENTION_HOURS);
        let events = McpEventRepository::new(&db_pool)
            .delete_older_than(chrono::Utc::now() - chrono::Duration::hours(event_retention_hours))
            .await
            .map_err(|e| systemprompt_provider_contracts::ProviderError::Internal(Box::new(e)))?;

        let duration_ms = start_time.elapsed().as_millis() as u64;

        if expired > 0 || deleted > 0 || external > 0 || events > 0 {
            info!(
                expired = expired,
                deleted = deleted,
                external = external,
                events = events,
                duration_ms = duration_ms,
                "MCP session cleanup completed"
            );
        }

        Ok(JobResult::success()
            .with_stats(expired + deleted + external + events, 0)
            .with_duration(duration_ms))
    }
}

systemprompt_provider_contracts::submit_job!(&McpSessionCleanupJob);
