//! The two marks a run row carries about its edges: the workspace a prepared
//! run runs in, written under the claim's lease, and when the origin's
//! `after_run` hook settled, written once the row is finished.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_identifiers::AgentRunId;

use super::{AgentRunRepository, Fenced, Lease};
use crate::error::AgentRunsResult;

impl AgentRunRepository {
    pub async fn record_workspace(
        &self,
        id: &AgentRunId,
        lease: &Lease,
        workspace: &Path,
    ) -> AgentRunsResult<Fenced> {
        let workspace = workspace.to_string_lossy();
        let result = sqlx::query!(
            r#"
            UPDATE agent_runs SET workspace_path = $4
            WHERE id = $1 AND claimed_by = $2 AND attempt = $3 AND claimed_at = $5
              AND status IN ('preparing', 'running')
            "#,
            id as _,
            lease.claimed_by(),
            lease.attempt(),
            workspace.as_ref(),
            lease.claimed_at(),
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(Fenced::from_rows(result.rows_affected()))
    }

    pub async fn update_after_hook_settled(&self, id: &AgentRunId) -> AgentRunsResult<bool> {
        let result = sqlx::query!(
            r#"
            UPDATE agent_runs SET after_hook_at = NOW()
            WHERE id = $1 AND finished_at IS NOT NULL
            "#,
            id as _,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }
}
