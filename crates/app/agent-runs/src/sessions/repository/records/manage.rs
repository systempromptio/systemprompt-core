//! The title a start records from its first prompt, and what an owner
//! changes on a `session_records` row: its title, whether it
//! is archived, and deleting it. Each is keyed by the session and its owner
//! together, so another user's session is never changed.
//!
//! A delete takes only a session that is not live: one that is running or
//! holds a call, a released `Remote` session whose state its node still
//! keeps, and a `Remote` session still idle on its runtime, are kept.
//! The session's log, transcript, grants and queued control go with it by
//! foreign key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, UserId};

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

impl SessionRepository {
    pub async fn update_title(
        conn: &mut PgConnection,
        context_id: &ContextId,
        user_id: &UserId,
        title: &str,
    ) -> SessionsResult<bool> {
        let updated = sqlx::query!(
            r#"UPDATE session_records SET title = $3 WHERE context_id = $1 AND user_id = $2"#,
            context_id as _,
            user_id as _,
            title,
        )
        .execute(&mut *conn)
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    pub async fn update_opening_title(
        conn: &mut PgConnection,
        context_id: &ContextId,
        title: &str,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"UPDATE session_records SET title = $2 WHERE context_id = $1 AND title IS NULL"#,
            context_id as _,
            title,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    pub async fn update_archived(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
        archived: bool,
    ) -> SessionsResult<bool> {
        let updated = sqlx::query!(
            r#"
            UPDATE session_records
            SET archived_at = CASE WHEN $3::bool THEN COALESCE(archived_at, NOW()) END
            WHERE context_id = $1 AND user_id = $2
            "#,
            context_id as _,
            user_id as _,
            archived,
        )
        .execute(self.pool())
        .await?;
        Ok(updated.rows_affected() == 1)
    }

    pub async fn delete_ended_record(
        &self,
        context_id: &ContextId,
        user_id: &UserId,
    ) -> SessionsResult<bool> {
        let deleted = sqlx::query!(
            r#"
            DELETE FROM session_records
            WHERE context_id = $1 AND user_id = $2
              AND state NOT IN ('running', 'awaiting_approval', 'released')
              AND NOT (mode = 'remote' AND state = 'idle')
            "#,
            context_id as _,
            user_id as _,
        )
        .execute(self.pool())
        .await?;
        Ok(deleted.rows_affected() == 1)
    }
}
