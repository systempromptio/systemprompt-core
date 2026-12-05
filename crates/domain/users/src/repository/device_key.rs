//! Whether a device key still stands (`user_api_keys` rows of kind device).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::ApiKeyId;

use crate::error::Result;
use crate::repository::UserRepository;

impl UserRepository {
    pub async fn is_device_key_active(
        &self,
        id: &ApiKeyId,
        issued_after: Option<DateTime<Utc>>,
    ) -> Result<bool> {
        let active = sqlx::query_scalar!(
            r#"
            SELECT EXISTS(
                SELECT 1 FROM user_api_keys
                WHERE id = $1 AND kind = 'device' AND revoked_at IS NULL
                  AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP)
                  AND ($2::timestamptz IS NULL OR created_at > $2)
            ) AS "active!"
            "#,
            id as _,
            issued_after,
        )
        .fetch_one(&*self.write_pool)
        .await?;
        Ok(active)
    }
}
