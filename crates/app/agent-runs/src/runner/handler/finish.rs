//! Finishing one claimed run: settle its report, fail a run that broke
//! before its outcome, and call `after_run` on the finished row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use super::super::hooks;
use super::{AgentRunHandler, unexecuted};
use crate::contract::AfterRun;
use crate::error::{AgentRunsError, AgentRunsResult};
use crate::execute::RunReport;
use crate::layout::RunLayout;
use crate::outcome::{ErrorClass, RunStatus};
use crate::repository::Released;
use crate::service::ClaimedRun;

impl AgentRunHandler {
    pub(super) async fn finish_failed(
        &self,
        claimed: &ClaimedRun,
        error: &AgentRunsError,
    ) -> AgentRunsResult<()> {
        let id = &claimed.row.id;
        tracing::error!(run_id = %id, %error, "agent run failed before it finished");
        let outcome = unexecuted(
            RunStatus::Failed,
            ErrorClass::HostCrashed,
            &error.to_string(),
        );
        claimed
            .repo
            .finish(id, &claimed.lease, &outcome, None)
            .await?
            .applied(id)
    }

    pub(super) async fn after(
        &self,
        claimed: &ClaimedRun,
        layout: RunLayout,
        workspace: Option<PathBuf>,
    ) {
        let Some(run_hooks) = &self.origin.hooks else {
            return;
        };
        let id = &claimed.row.id;
        let row = match claimed.repo.find_run(id).await {
            Ok(Some(row)) if row.status.is_terminal() => row,
            Ok(_) => return,
            Err(error) => {
                tracing::warn!(run_id = %id, %error, "after_run skipped: the finished row is unreadable");
                return;
            },
        };
        let after = AfterRun {
            run_id: id.clone(),
            origin: self.origin.decl.name.clone(),
            row,
            workspace: workspace.unwrap_or_else(|| layout.workspace.clone()),
            layout,
        };
        if let Err(error) = hooks::after_run(run_hooks, after, self.origin.decl.hook_timeout).await
        {
            tracing::warn!(run_id = %id, origin = %self.origin.decl.name, %error, "after_run hook failed; only after_hook_at is recorded");
        }
        if let Err(error) = claimed.repo.update_after_hook_settled(id).await {
            tracing::warn!(run_id = %id, %error, "after_hook_at not recorded");
        }
    }
}

pub(super) async fn settle(claimed: &ClaimedRun, report: &RunReport) -> AgentRunsResult<()> {
    let id = &claimed.row.id;
    if claimed.interrupted()
        && report.outcome.status == RunStatus::Cancelled
        && !claimed.repo.find_cancel_requested(id).await?
    {
        let released = claimed
            .repo
            .release(id, &claimed.lease, claimed.max_releases)
            .await?
            .applied(id)?;
        if released == Released::Exhausted {
            tracing::warn!(run_id = %id, "agent run interrupted by shutdown too often; failed");
        } else {
            tracing::info!(run_id = %id, "agent run interrupted by shutdown; released");
        }
        return Ok(());
    }
    let diff = serde_json::to_value(&report.diff)?;
    claimed
        .repo
        .finish(id, &claimed.lease, &report.outcome, Some(&diff))
        .await?
        .applied(id)
}
