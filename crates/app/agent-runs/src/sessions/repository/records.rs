//! `session_records` rows: one per session, owned by one user.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, UserId};

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

/// A session record to create.
#[derive(Debug, Clone, Copy)]
pub struct NewSessionRecord<'a> {
    pub context_id: &'a ContextId,
    pub user_id: &'a UserId,
    pub agent: &'a AgentName,
    pub mode: &'a str,
    pub provenance: &'a str,
    pub device_id: Option<&'a DeviceId>,
    pub isolation: Option<&'a str>,
    // JSON: the session's `WorkspaceSource`, stored as written.
    pub workspace: &'a serde_json::Value,
}

/// A session record with its list fields, as stored.
#[derive(Debug, Clone)]
pub struct SessionRow {
    pub context_id: ContextId,
    pub user_id: UserId,
    pub agent_name: AgentName,
    pub mode: String,
    pub provenance: String,
    pub device_id: Option<DeviceId>,
    pub state: String,
    pub title: String,
    pub pending_approvals: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// The ownership and addressing of a session, read under its row lock.
#[derive(Debug, Clone)]
pub struct LockedRecord {
    pub user_id: UserId,
    pub provenance: String,
    pub device_id: Option<DeviceId>,
}

/// The list filters as stored text, and the keyset position to continue
/// after.
#[derive(Debug, Clone, Copy)]
pub struct ListFilter<'a> {
    pub states: &'a [String],
    pub modes: &'a [String],
    pub after: Option<(DateTime<Utc>, &'a str)>,
    pub limit: i64,
}

impl SessionRepository {
    pub async fn insert_record(
        conn: &mut PgConnection,
        record: NewSessionRecord<'_>,
    ) -> SessionsResult<bool> {
        let created = sqlx::query_scalar!(
            r#"
            INSERT INTO session_records
                (context_id, user_id, agent_name, mode, provenance, device_id, isolation, workspace)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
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
                   r.state, COALESCE(c.name, r.agent_name) AS "title!",
                   (SELECT COUNT(DISTINCT a.call_id) FROM session_events e
                    JOIN approval_requests a ON a.call_id = e.event #>> '{value,approval,call_id}'
                    WHERE e.context_id = r.context_id AND e.custom_name = 'approval_requested'
                      AND a.status = 'pending' AND a.expires_at > NOW()) AS "pending_approvals!",
                   r.created_at, r.updated_at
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
            state: r.state,
            title: r.title,
            pending_approvals: r.pending_approvals,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }))
    }

    pub async fn find_session(&self, context_id: &ContextId) -> SessionsResult<Option<SessionRow>> {
        let row = sqlx::query!(
            r#"
            SELECT r.context_id AS "context_id: ContextId", r.user_id AS "user_id: UserId",
                   r.agent_name, r.mode, r.provenance, r.device_id AS "device_id: DeviceId",
                   r.state, COALESCE(c.name, r.agent_name) AS "title!",
                   (SELECT COUNT(DISTINCT a.call_id) FROM session_events e
                    JOIN approval_requests a ON a.call_id = e.event #>> '{value,approval,call_id}'
                    WHERE e.context_id = r.context_id AND e.custom_name = 'approval_requested'
                      AND a.status = 'pending' AND a.expires_at > NOW()) AS "pending_approvals!",
                   r.created_at, r.updated_at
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
            state: r.state,
            title: r.title,
            pending_approvals: r.pending_approvals,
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
                   r.state, COALESCE(c.name, r.agent_name) AS "title!",
                   (SELECT COUNT(DISTINCT a.call_id) FROM session_events e
                    JOIN approval_requests a ON a.call_id = e.event #>> '{value,approval,call_id}'
                    WHERE e.context_id = r.context_id AND e.custom_name = 'approval_requested'
                      AND a.status = 'pending' AND a.expires_at > NOW()) AS "pending_approvals!",
                   r.created_at, r.updated_at
            FROM session_records r
            LEFT JOIN user_contexts c ON c.context_id = r.context_id
            WHERE r.user_id = $1
              AND (cardinality($2::text[]) = 0 OR r.state = ANY($2::text[]))
              AND (cardinality($3::text[]) = 0 OR r.mode = ANY($3::text[]))
              AND ($4::timestamptz IS NULL OR (r.updated_at, r.context_id) < ($4::timestamptz, $5::text))
            ORDER BY r.updated_at DESC, r.context_id DESC
            LIMIT $6
            "#,
            user_id as _,
            filter.states,
            filter.modes,
            after_at,
            after_id,
            filter.limit,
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
                state: r.state,
                title: r.title,
                pending_approvals: r.pending_approvals,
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
                   device_id AS "device_id: DeviceId"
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
                SELECT 1 FROM session_events e
                JOIN approval_requests a ON a.call_id = e.event #>> '{value,approval,call_id}'
                WHERE e.context_id = r.context_id AND e.custom_name = 'approval_requested'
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
}
