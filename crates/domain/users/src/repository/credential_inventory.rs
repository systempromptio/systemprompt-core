//! Estate-wide credential reads on the user repository: API keys and device
//! certificates across every holder, for admin surfaces that page by person
//! and then open the credentials of the people on the page.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{ApiKeyId, DeviceCertId, UserId};

use crate::error::Result;
use crate::models::{UserApiKey, UserApiKeyRow, UserDeviceCert};
use crate::repository::UserRepository;

/// One person's credentials of one kind, counted.
///
/// `active` is unrevoked and, for an API key, unexpired. `last_used_at` and
/// `next_expires_at` are always `None` for device certificates, which record
/// neither.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialHolder {
    pub user_id: UserId,
    pub total: i64,
    pub active: i64,
    pub revoked: i64,
    pub newest_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub next_expires_at: Option<DateTime<Utc>>,
}

impl UserRepository {
    pub async fn list_api_key_holders(&self) -> Result<Vec<CredentialHolder>> {
        Ok(sqlx::query_as!(
            CredentialHolder,
            r#"
            SELECT user_id AS "user_id!: UserId",
                   COUNT(*)::bigint AS "total!",
                   COUNT(*) FILTER (WHERE revoked_at IS NULL
                       AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP))::bigint AS "active!",
                   COUNT(*) FILTER (WHERE revoked_at IS NOT NULL)::bigint AS "revoked!",
                   MAX(created_at) AS "newest_at!",
                   MAX(last_used_at) AS last_used_at,
                   MIN(expires_at) FILTER (WHERE revoked_at IS NULL
                       AND expires_at > CURRENT_TIMESTAMP) AS next_expires_at
            FROM user_api_keys
            GROUP BY user_id
            ORDER BY MAX(created_at) DESC, user_id
            "#
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn list_device_cert_holders(&self) -> Result<Vec<CredentialHolder>> {
        Ok(sqlx::query_as!(
            CredentialHolder,
            r#"
            SELECT user_id AS "user_id!: UserId",
                   COUNT(*)::bigint AS "total!",
                   COUNT(*) FILTER (WHERE revoked_at IS NULL)::bigint AS "active!",
                   COUNT(*) FILTER (WHERE revoked_at IS NOT NULL)::bigint AS "revoked!",
                   MAX(enrolled_at) AS "newest_at!",
                   NULL::timestamptz AS last_used_at,
                   NULL::timestamptz AS next_expires_at
            FROM user_device_certs
            GROUP BY user_id
            ORDER BY MAX(enrolled_at) DESC, user_id
            "#
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn list_api_keys_for_users(&self, user_ids: &[UserId]) -> Result<Vec<UserApiKey>> {
        let rows = sqlx::query_as!(
            UserApiKeyRow,
            r#"
            SELECT k.id, k.user_id as "user_id: UserId", k.name, k.key_prefix, k.key_hash,
                   k.created_at, k.last_used_at, k.expires_at, k.revoked_at,
                   k.model_allowlist, k.budget_microdollars, k.max_requests,
                   k.request_window_seconds, k.purpose, k.kind AS "kind: crate::models::ApiKeyKind",
                   k.issued_by as "issued_by: UserId",
                   ARRAY(SELECT s.dimension FROM user_api_key_scopes s
                         WHERE s.key_id = k.id ORDER BY s.dimension) AS "scope_dimensions!",
                   ARRAY(SELECT s.value FROM user_api_key_scopes s
                         WHERE s.key_id = k.id ORDER BY s.dimension) AS "scope_values!"
            FROM user_api_keys k
            WHERE k.user_id = ANY($1)
            ORDER BY k.user_id, k.created_at DESC, k.id
            "#,
            user_ids as _,
        )
        .fetch_all(&*self.pool)
        .await?;
        Ok(rows.into_iter().map(UserApiKey::from).collect())
    }

    pub async fn list_device_certs_for_users(
        &self,
        user_ids: &[UserId],
    ) -> Result<Vec<UserDeviceCert>> {
        Ok(sqlx::query_as!(
            UserDeviceCert,
            r#"
            SELECT id, user_id as "user_id: UserId", fingerprint, label, enrolled_at, revoked_at
            FROM user_device_certs
            WHERE user_id = ANY($1)
            ORDER BY user_id, enrolled_at DESC, id
            "#,
            user_ids as _,
        )
        .fetch_all(&*self.pool)
        .await?)
    }

    pub async fn find_device_cert(&self, id: &DeviceCertId) -> Result<Option<UserDeviceCert>> {
        Ok(sqlx::query_as!(
            UserDeviceCert,
            r#"
            SELECT id, user_id as "user_id: UserId", fingerprint, label, enrolled_at, revoked_at
            FROM user_device_certs
            WHERE id = $1
            "#,
            id as _,
        )
        .fetch_optional(&*self.write_pool)
        .await?)
    }

    pub async fn revoke_api_keys(&self, ids: &[ApiKeyId]) -> Result<u64> {
        let result = sqlx::query!(
            r#"
            UPDATE user_api_keys
            SET revoked_at = CURRENT_TIMESTAMP
            WHERE id = ANY($1) AND revoked_at IS NULL
            "#,
            ids as _,
        )
        .execute(&*self.write_pool)
        .await?;
        Ok(result.rows_affected())
    }

    pub async fn revoke_device_certs(&self, ids: &[DeviceCertId]) -> Result<u64> {
        let mut tx = self.write_pool.begin().await?;
        let result = sqlx::query!(
            r#"
            UPDATE user_device_certs
            SET revoked_at = CURRENT_TIMESTAMP
            WHERE id = ANY($1) AND revoked_at IS NULL
            "#,
            ids as _,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM user_device_push_tokens WHERE device_id = ANY($1)",
            ids as _,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(result.rows_affected())
    }
}
