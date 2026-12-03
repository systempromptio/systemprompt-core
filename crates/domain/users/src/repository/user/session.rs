//! User session-row persistence.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{SessionId, UserId};

use crate::error::Result;
use crate::models::UserSession;
use crate::repository::{MAX_PAGE_SIZE, UserRepository};

/// The latest session activity one user has recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionActivity {
    pub user_id: UserId,
    pub last_activity_at: DateTime<Utc>,
}

impl UserRepository {
    pub async fn list_last_session_activity(
        &self,
        user_ids: Option<&[UserId]>,
    ) -> Result<Vec<SessionActivity>> {
        Ok(sqlx::query_as!(
            SessionActivity,
            r#"
            SELECT user_id AS "user_id!: UserId", MAX(last_activity_at) AS "last_activity_at!"
            FROM user_sessions
            WHERE user_id IS NOT NULL AND last_activity_at IS NOT NULL
              AND ($1::text[] IS NULL OR user_id = ANY($1))
            GROUP BY user_id
            "#,
            user_ids as _
        )
        .fetch_all(&*self.write_pool)
        .await?)
    }

    pub async fn list_sessions(&self, user_id: &UserId) -> Result<Vec<UserSession>> {
        let rows = sqlx::query_as!(
            UserSession,
            r#"
            SELECT session_id as "session_id: SessionId", user_id as "user_id: UserId", ip_address, user_agent, device_type,
                   started_at, last_activity_at, ended_at, expires_at, revoked_at, session_source,
                   request_count
            FROM user_sessions
            WHERE user_id = $1
            ORDER BY last_activity_at DESC
            "#,
            user_id as _
        )
        .fetch_all(&*self.pool)
        .await?;

        Ok(rows)
    }

    pub async fn list_active_sessions(&self, user_id: &UserId) -> Result<Vec<UserSession>> {
        let rows = sqlx::query_as!(
            UserSession,
            r#"
            SELECT session_id as "session_id: SessionId", user_id as "user_id: UserId", ip_address, user_agent, device_type,
                   started_at, last_activity_at, ended_at, expires_at, revoked_at, session_source,
                   request_count
            FROM user_sessions
            WHERE user_id = $1 AND ended_at IS NULL
            ORDER BY last_activity_at DESC
            "#,
            user_id as _
        )
        .fetch_all(&*self.write_pool)
        .await?;

        Ok(rows)
    }

    pub async fn list_recent_sessions(
        &self,
        user_id: &UserId,
        limit: i64,
    ) -> Result<Vec<UserSession>> {
        let safe_limit = limit.min(MAX_PAGE_SIZE);
        let rows = sqlx::query_as!(
            UserSession,
            r#"
            SELECT session_id as "session_id: SessionId", user_id as "user_id: UserId", ip_address, user_agent, device_type,
                   started_at, last_activity_at, ended_at, expires_at, revoked_at, session_source,
                   request_count
            FROM user_sessions
            WHERE user_id = $1
            ORDER BY last_activity_at DESC
            LIMIT $2
            "#,
            user_id as _,
            safe_limit
        )
        .fetch_all(&*self.pool)
        .await?;

        Ok(rows)
    }

    pub async fn session_exists(&self, session_id: &SessionId) -> Result<bool> {
        let exists = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM user_sessions WHERE session_id = $1 AND ended_at IS NULL) as "exists!""#,
            session_id as _
        )
        .fetch_one(&*self.write_pool)
        .await?;

        Ok(exists)
    }

    pub async fn end_session(&self, session_id: &SessionId) -> Result<bool> {
        let result = sqlx::query!(
            r#"
            UPDATE user_sessions
            SET ended_at = $1
            WHERE session_id = $2 AND ended_at IS NULL
            "#,
            Utc::now(),
            session_id as _
        )
        .execute(&*self.write_pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }

    pub async fn end_all_sessions(&self, user_id: &UserId) -> Result<u64> {
        let result = sqlx::query!(
            r#"
            UPDATE user_sessions
            SET ended_at = $1
            WHERE user_id = $2 AND ended_at IS NULL
            "#,
            Utc::now(),
            user_id as _
        )
        .execute(&*self.write_pool)
        .await?;

        Ok(result.rows_affected())
    }
}
