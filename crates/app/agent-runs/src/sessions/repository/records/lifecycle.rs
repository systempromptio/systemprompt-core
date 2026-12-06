//! The `Remote` lifecycle on `session_records`: a finished turn releases a
//! running session on its node and stamps `released_at`, the next message
//! claims it back, the retention sweep lists one node's released sessions
//! and those another node released that outlived twice the retention, and a
//! released one is ended. Each move is one conditional update,
//! so a release, a re-launch and an end of the same record never both win.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use systemprompt_identifiers::{AgentName, ContextId, InstanceId, ModelId, UserId};
use systemprompt_models::ai::EffortLevel;

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

/// A released session claimed back for a re-launch: the agent, the model, the
/// effort level and the workspace it was started with.
#[derive(Debug, Clone)]
pub struct ClaimedRecord {
    pub agent: AgentName,
    pub model: Option<ModelId>,
    pub effort: Option<EffortLevel>,
    // JSON: the session's `WorkspaceSource`, stored as written.
    pub workspace: serde_json::Value,
}

impl SessionRepository {
    pub async fn update_released(
        conn: &mut PgConnection,
        context_id: &ContextId,
        node_id: &InstanceId,
    ) -> SessionsResult<bool> {
        let released = sqlx::query!(
            r#"
            UPDATE session_records
            SET state = 'released', node_id = $2, released_at = NOW(), updated_at = NOW()
            WHERE context_id = $1 AND mode = 'remote'
              AND state IN ('running', 'awaiting_approval')
            "#,
            context_id as _,
            node_id as _,
        )
        .execute(&mut *conn)
        .await?;
        Ok(released.rows_affected() == 1)
    }

    pub async fn update_claimed_relaunch(
        conn: &mut PgConnection,
        context_id: &ContextId,
        user_id: &UserId,
        node_id: &InstanceId,
    ) -> SessionsResult<Option<ClaimedRecord>> {
        let row = sqlx::query!(
            r#"
            UPDATE session_records SET state = 'running', updated_at = NOW()
            WHERE context_id = $1 AND user_id = $2 AND state = 'released' AND node_id = $3
            RETURNING agent_name, model, effort, workspace
            "#,
            context_id as _,
            user_id as _,
            node_id as _,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| ClaimedRecord {
            agent: AgentName::new(r.agent_name),
            model: r.model.map(ModelId::new),
            effort: r.effort.map(EffortLevel::new),
            workspace: r.workspace,
        }))
    }

    pub async fn list_released_before(
        &self,
        node_id: &InstanceId,
        before: DateTime<Utc>,
        limit: i64,
    ) -> SessionsResult<Vec<(ContextId, UserId)>> {
        let rows = sqlx::query!(
            r#"
            SELECT context_id AS "context_id: ContextId", user_id AS "user_id: UserId"
            FROM session_records
            WHERE state = 'released' AND node_id = $1 AND released_at < $2
            ORDER BY released_at
            LIMIT $3
            "#,
            node_id as _,
            before,
            limit,
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.context_id, r.user_id))
            .collect())
    }

    pub async fn list_released_elsewhere_before(
        &self,
        node_id: &InstanceId,
        before: DateTime<Utc>,
        limit: i64,
    ) -> SessionsResult<Vec<ContextId>> {
        let rows = sqlx::query_scalar!(
            r#"
            SELECT context_id AS "context_id: ContextId"
            FROM session_records
            WHERE state = 'released' AND node_id <> $1 AND released_at < $2
            ORDER BY released_at
            LIMIT $3
            "#,
            node_id as _,
            before,
            limit,
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows)
    }

    pub async fn update_ended_released(
        conn: &mut PgConnection,
        context_id: &ContextId,
        state: &str,
        // JSON: the stored workspace column, returned for the caller to decode.
    ) -> SessionsResult<Option<serde_json::Value>> {
        let workspace = sqlx::query_scalar!(
            r#"
            UPDATE session_records SET state = $2, updated_at = NOW()
            WHERE context_id = $1 AND state = 'released'
            RETURNING workspace
            "#,
            context_id as _,
            state,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(workspace)
    }
}
