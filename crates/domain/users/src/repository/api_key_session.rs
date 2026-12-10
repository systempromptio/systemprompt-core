//! The gateway session bound to each API key (`api_key_sessions`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ApiKeyId, SessionId};

use crate::error::{Result, UserError};
use crate::repository::UserRepository;

impl UserRepository {
    pub async fn find_api_key_session(&self, api_key_id: &ApiKeyId) -> Result<Option<SessionId>> {
        let row = sqlx::query_scalar!(
            "SELECT session_id FROM api_key_sessions WHERE api_key_id = $1",
            api_key_id as _,
        )
        .fetch_optional(&*self.write_pool)
        .await?;
        Ok(row.map(SessionId::new))
    }

    pub async fn set_api_key_session(
        &self,
        api_key_id: &ApiKeyId,
        session_id: &SessionId,
    ) -> Result<()> {
        let mut tx = self.write_pool.begin().await?;
        let live = sqlx::query_scalar!(
            r#"
            SELECT (revoked_at IS NULL
                    AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP)) AS "live!"
            FROM user_api_keys
            WHERE id = $1
            FOR SHARE
            "#,
            api_key_id as _,
        )
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or(false);
        if !live {
            sqlx::query!(
                "UPDATE user_sessions SET revoked_at = CURRENT_TIMESTAMP WHERE session_id = $1 AND \
                 revoked_at IS NULL",
                session_id as _
            )
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            return Err(UserError::ApiKeyNotLive(api_key_id.clone()));
        }
        sqlx::query!(
            r#"
            INSERT INTO api_key_sessions (api_key_id, session_id)
            VALUES ($1, $2)
            ON CONFLICT (api_key_id)
            DO UPDATE SET session_id = EXCLUDED.session_id, bound_at = CURRENT_TIMESTAMP
            WHERE api_key_sessions.session_id IS DISTINCT FROM EXCLUDED.session_id
            "#,
            api_key_id as _,
            session_id as _,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
