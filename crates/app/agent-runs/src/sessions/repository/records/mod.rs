//! `session_records` rows: one per session, owned by one user. What an owner
//! sets on a record, and deleting one, is in `manage`; the `Remote` release
//! and re-launch moves are in `lifecycle`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{
    AgentName, ContextId, DeviceId, InstanceId, ScheduledJobId, UserId,
};
use systemprompt_models::ai::EffortLevel;

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

mod lifecycle;
mod manage;
pub(crate) use lifecycle::ClaimedRecord;
pub(crate) mod rows;
pub(crate) use rows::{ListFilter, LockedRecord, NewSessionRecord, SessionRow};

impl SessionRepository {
    pub async fn insert_record(
        conn: &mut PgConnection,
        record: NewSessionRecord<'_>,
    ) -> SessionsResult<bool> {
        let created = sqlx::query_scalar!(
            r#"
            INSERT INTO session_records
                (context_id, user_id, agent_name, mode, provenance, device_id, isolation, workspace,
                 node_id, schedule_id, model, effort)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            ON CONFLICT (context_id) DO NOTHING
            RETURNING context_id
            "#,
            record.context_id as _,
            record.user_id as _,
            record.agent.as_str(),
            record.mode,
            record.provenance,
            record.device_id as _,
            record.isolation,
            record.workspace,
            record.node_id as _,
            record.schedule_id as _,
            record.model as _,
            record.effort.map(EffortLevel::as_str),
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(created.is_some())
    }

    pub async fn find_owned_session(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
    ) -> SessionsResult<Option<SessionRow>> {
        let row = sqlx::query!(
            r#"
            SELECT r.context_id AS "context_id: ContextId", r.user_id AS "user_id: UserId",
                   r.agent_name, r.mode, r.provenance, r.device_id AS "device_id: DeviceId",
                   r.schedule_id AS "schedule_id: ScheduledJobId", r.state, COALESCE(r.title, c.name, r.agent_name) AS "title!",
                   (SELECT COUNT(*) FROM approval_requests a
                    WHERE a.context_id = r.context_id
                      AND a.status = 'pending' AND a.expires_at > NOW()) AS "pending_approvals!",
                   (r.provenance = 'device' AND (r.device_seen_at IS NULL
                    OR r.device_seen_at < NOW() - INTERVAL '90 seconds')) AS "device_offline!",
                   r.created_at, r.updated_at, (r.archived_at IS NOT NULL) AS "archived!"
            FROM session_records r
            LEFT JOIN user_contexts c ON c.context_id = r.context_id
            WHERE r.context_id = $1 AND r.user_id = $2
            "#,
            context_id as _,
            user_id as _,
        )
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map(|r| SessionRow {
            context_id: r.context_id,
            user_id: r.user_id,
            agent_name: AgentName::new(r.agent_name),
            mode: r.mode,
            provenance: r.provenance,
            device_id: r.device_id,
            schedule_id: r.schedule_id,
            state: r.state,
            title: r.title,
            pending_approvals: r.pending_approvals,
            device_offline: r.device_offline,
            archived: r.archived,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }))
    }

    pub async fn find_session(&self, context_id: &ContextId) -> SessionsResult<Option<SessionRow>> {
        let row = sqlx::query!(
            r#"
            SELECT r.context_id AS "context_id: ContextId", r.user_id AS "user_id: UserId",
                   r.agent_name, r.mode, r.provenance, r.device_id AS "device_id: DeviceId",
                   r.schedule_id AS "schedule_id: ScheduledJobId", r.state, COALESCE(r.title, c.name, r.agent_name) AS "title!",
                   (SELECT COUNT(*) FROM approval_requests a
                    WHERE a.context_id = r.context_id
                      AND a.status = 'pending' AND a.expires_at > NOW()) AS "pending_approvals!",
                   (r.provenance = 'device' AND (r.device_seen_at IS NULL
                    OR r.device_seen_at < NOW() - INTERVAL '90 seconds')) AS "device_offline!",
                   r.created_at, r.updated_at, (r.archived_at IS NOT NULL) AS "archived!"
            FROM session_records r
            LEFT JOIN user_contexts c ON c.context_id = r.context_id
            WHERE r.context_id = $1
            "#,
            context_id as _,
        )
        .fetch_optional(self.pool())
        .await?;
        Ok(row.map(|r| SessionRow {
            context_id: r.context_id,
            user_id: r.user_id,
            agent_name: AgentName::new(r.agent_name),
            mode: r.mode,
            provenance: r.provenance,
            device_id: r.device_id,
            schedule_id: r.schedule_id,
            state: r.state,
            title: r.title,
            pending_approvals: r.pending_approvals,
            device_offline: r.device_offline,
            archived: r.archived,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }))
    }

    pub async fn list_owned_sessions(
        &self,
        user_id: &UserId,
        filter: ListFilter<'_>,
    ) -> SessionsResult<Vec<SessionRow>> {
        let (after_at, after_id) = filter.after.unzip();
        let rows = sqlx::query!(
            r#"
            SELECT r.context_id AS "context_id: ContextId", r.user_id AS "user_id: UserId",
                   r.agent_name, r.mode, r.provenance, r.device_id AS "device_id: DeviceId",
                   r.schedule_id AS "schedule_id: ScheduledJobId", r.state, COALESCE(r.title, c.name, r.agent_name) AS "title!",
                   (SELECT COUNT(*) FROM approval_requests a
                    WHERE a.context_id = r.context_id
                      AND a.status = 'pending' AND a.expires_at > NOW()) AS "pending_approvals!",
                   (r.provenance = 'device' AND (r.device_seen_at IS NULL
                    OR r.device_seen_at < NOW() - INTERVAL '90 seconds')) AS "device_offline!",
                   r.created_at, r.updated_at, (r.archived_at IS NOT NULL) AS "archived!"
            FROM session_records r
            LEFT JOIN user_contexts c ON c.context_id = r.context_id
            WHERE r.user_id = $1
              AND (cardinality($2::text[]) = 0 OR r.state = ANY($2::text[]))
              AND (cardinality($3::text[]) = 0 OR r.mode = ANY($3::text[]))
              AND ($4::timestamptz IS NULL OR (r.updated_at, r.context_id) < ($4::timestamptz, $5::text))
              AND (r.archived_at IS NOT NULL) = $6
              AND ($8::text IS NULL OR r.schedule_id = $8::text)
              AND ($9::text IS NULL OR (r.provenance = 'schedule') = ($9::text = 'schedule'))
            ORDER BY r.updated_at DESC, r.context_id DESC
            LIMIT $7
            "#,
            user_id as _,
            filter.states,
            filter.modes,
            after_at,
            after_id,
            filter.archived,
            filter.limit,
            filter.schedule as _,
            filter.origin,
        )
        .fetch_all(self.pool())
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| SessionRow {
                context_id: r.context_id,
                user_id: r.user_id,
                agent_name: AgentName::new(r.agent_name),
                mode: r.mode,
                provenance: r.provenance,
                device_id: r.device_id,
                schedule_id: r.schedule_id,
                state: r.state,
                title: r.title,
                pending_approvals: r.pending_approvals,
                device_offline: r.device_offline,
                archived: r.archived,
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
            .collect())
    }

    pub async fn lock_record(
        conn: &mut PgConnection,
        context_id: &ContextId,
    ) -> SessionsResult<Option<LockedRecord>> {
        let row = sqlx::query!(
            r#"
            SELECT user_id AS "user_id: UserId", provenance,
                   device_id AS "device_id: DeviceId", state,
                   node_id AS "node_id: InstanceId"
            FROM session_records WHERE context_id = $1
            FOR UPDATE
            "#,
            context_id as _,
        )
        .fetch_optional(&mut *conn)
        .await?;
        Ok(row.map(|r| LockedRecord {
            user_id: r.user_id,
            provenance: r.provenance,
            device_id: r.device_id,
            state: r.state,
            node_id: r.node_id,
        }))
    }

    pub async fn update_state(
        conn: &mut PgConnection,
        context_id: &ContextId,
        state: &str,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"UPDATE session_records SET state = $2, updated_at = NOW() WHERE context_id = $1"#,
            context_id as _,
            state,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    pub async fn update_touched(
        conn: &mut PgConnection,
        context_id: &ContextId,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"UPDATE session_records SET updated_at = NOW() WHERE context_id = $1"#,
            context_id as _,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    pub async fn update_resumed_when_answered(
        conn: &mut PgConnection,
        context_id: &ContextId,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"
            UPDATE session_records r SET state = 'running', updated_at = NOW()
            WHERE r.context_id = $1 AND r.state = 'awaiting_approval'
              AND NOT EXISTS (
                SELECT 1 FROM approval_requests a
                WHERE a.context_id = r.context_id
                  AND a.status = 'pending' AND a.expires_at > NOW())
            "#,
            context_id as _,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    pub async fn lock_owner_starts(
        conn: &mut PgConnection,
        user_id: &UserId,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"SELECT 1 AS "locked!" FROM (SELECT pg_advisory_xact_lock(hashtextextended($1, 4021))) AS held"#,
            user_id as _,
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(())
    }

    pub async fn count_active_remote(
        conn: &mut PgConnection,
        user_id: &UserId,
    ) -> SessionsResult<i64> {
        let count = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!" FROM session_records
            WHERE user_id = $1 AND mode = 'remote'
              AND state IN ('running', 'awaiting_approval', 'idle')
            "#,
            user_id as _,
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(count)
    }

    pub async fn count_active_remote_all(conn: &mut PgConnection) -> SessionsResult<i64> {
        let count = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!" FROM session_records
            WHERE mode = 'remote'
              AND state IN ('running', 'awaiting_approval', 'idle')
            "#,
        )
        .fetch_one(&mut *conn)
        .await?;
        Ok(count)
    }

    pub async fn count_active_remote_fleet(&self) -> SessionsResult<i64> {
        let mut conn = self.pool.acquire().await?;
        Self::count_active_remote_all(&mut conn).await
    }
}
