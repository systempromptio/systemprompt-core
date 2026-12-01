//! What the instance keeps of a publishing device on its session records:
//! when it was last heard from, and how far each session's log reaches.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, DeviceId, UserId};

use super::SessionRepository;
use crate::sessions::error::SessionsResult;

impl SessionRepository {
    pub async fn update_device_seen(
        conn: &mut PgConnection,
        device_id: &DeviceId,
        user_id: &UserId,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"
            UPDATE session_records SET device_seen_at = NOW()
            WHERE device_id = $1 AND user_id = $2
            "#,
            device_id as _,
            user_id as _,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }

    pub async fn update_acknowledged_seq(
        conn: &mut PgConnection,
        context_id: &ContextId,
        seq: i64,
    ) -> SessionsResult<()> {
        sqlx::query!(
            r#"UPDATE session_records SET acknowledged_seq = $2 WHERE context_id = $1"#,
            context_id as _,
            seq,
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    }
}
