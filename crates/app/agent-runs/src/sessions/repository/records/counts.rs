//! Counts over `session_records`: an owner's live `Remote` sessions, the
//! same across every owner, and that fleet count from the pool.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::UserId;

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

impl SessionRepository {
    pub async fn count_active_remote(
        conn: &mut PgConnection,
        user_id: &UserId,
    ) -> SessionsResult<i64> {
        let count = sqlx::query_scalar!(
            r#"
            SELECT COUNT(*) AS "count!" FROM session_records
            WHERE user_id = $1 AND mode = 'remote'
              AND state IN ('running', 'awaiting_approval', 'idle')
              AND parent_context_id IS NULL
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
              AND parent_context_id IS NULL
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
