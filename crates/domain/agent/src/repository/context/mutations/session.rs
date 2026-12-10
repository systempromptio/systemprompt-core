//! Session context mutations run on a caller-held connection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;

use crate::models::context::ContextKind;
use crate::repository::context::ContextRepository;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_traits::RepositoryError;

impl ContextRepository {
    pub async fn ensure_session_context(
        conn: &mut PgConnection,
        context_id: &ContextId,
        user_id: &UserId,
        name: &str,
    ) -> Result<(), RepositoryError> {
        let owned = sqlx::query_scalar!(
            r#"WITH inserted AS (
                INSERT INTO user_contexts (context_id, user_id, name, kind, created_at, updated_at)
                VALUES ($1, $2, $3, $4, NOW(), NOW())
                ON CONFLICT (context_id) DO NOTHING
                RETURNING 1
            )
            SELECT (EXISTS (SELECT 1 FROM inserted)
                    OR EXISTS (SELECT 1 FROM user_contexts
                               WHERE context_id = $1 AND user_id = $2)) AS "owned!""#,
            context_id as _,
            user_id as _,
            name,
            ContextKind::Session as _,
        )
        .fetch_one(&mut *conn)
        .await?;
        if owned {
            return Ok(());
        }
        Err(RepositoryError::not_found(
            "context",
            format!("{context_id} for user {user_id}"),
        ))
    }

    pub async fn update_session_context_name(
        conn: &mut PgConnection,
        context_id: &ContextId,
        user_id: &UserId,
        name: &str,
    ) -> Result<(), RepositoryError> {
        sqlx::query!(
            r#"UPDATE user_contexts SET name = $3, updated_at = NOW()
               WHERE context_id = $1 AND user_id = $2 AND kind = $4 AND name <> $3"#,
            context_id as _,
            user_id as _,
            name,
            ContextKind::Session as _,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }
}
