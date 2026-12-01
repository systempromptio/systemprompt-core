//! Device-certificate persistence on the user repository. Revoking a device
//! removes its push tokens in the same transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DeviceCertId, UserId};

use crate::error::Result;
use crate::models::UserDeviceCert;
use crate::repository::UserRepository;

#[derive(Debug)]
pub struct EnrollDeviceCertParams<'a> {
    pub id: &'a DeviceCertId,
    pub user_id: &'a UserId,
    pub fingerprint: &'a str,
    pub label: &'a str,
}

impl UserRepository {
    pub async fn enroll_device_cert(
        &self,
        params: EnrollDeviceCertParams<'_>,
    ) -> Result<UserDeviceCert> {
        let row = sqlx::query_as!(
            UserDeviceCert,
            r#"
            INSERT INTO user_device_certs (id, user_id, fingerprint, label)
            VALUES ($1, $2, $3, $4)
            RETURNING id, user_id as "user_id: UserId", fingerprint, label, enrolled_at, revoked_at
            "#,
            params.id as _,
            params.user_id as _,
            params.fingerprint,
            params.label,
        )
        .fetch_one(&*self.write_pool)
        .await?;
        Ok(row)
    }

    pub async fn find_active_device_cert_by_fingerprint(
        &self,
        fingerprint: &str,
    ) -> Result<Option<UserDeviceCert>> {
        let row = sqlx::query_as!(
            UserDeviceCert,
            r#"
            SELECT id, user_id as "user_id: UserId", fingerprint, label, enrolled_at, revoked_at
            FROM user_device_certs
            WHERE fingerprint = $1 AND revoked_at IS NULL
            "#,
            fingerprint,
        )
        .fetch_optional(&*self.write_pool)
        .await?;
        Ok(row)
    }

    pub async fn list_device_certs_for_user(
        &self,
        user_id: &UserId,
    ) -> Result<Vec<UserDeviceCert>> {
        let rows = sqlx::query_as!(
            UserDeviceCert,
            r#"
            SELECT id, user_id as "user_id: UserId", fingerprint, label, enrolled_at, revoked_at
            FROM user_device_certs
            WHERE user_id = $1
            ORDER BY enrolled_at DESC
            "#,
            user_id as _,
        )
        .fetch_all(&*self.write_pool)
        .await?;
        Ok(rows)
    }

    pub async fn revoke_all_device_certs_for_user(&self, user_id: &UserId) -> Result<u64> {
        let mut tx = self.write_pool.begin().await?;
        let result = sqlx::query!(
            r#"
            UPDATE user_device_certs
            SET revoked_at = CURRENT_TIMESTAMP
            WHERE user_id = $1 AND revoked_at IS NULL
            "#,
            user_id as _,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM user_device_push_tokens WHERE user_id = $1",
            user_id as _,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(result.rows_affected())
    }

    pub async fn revoke_device_cert(&self, id: &DeviceCertId, user_id: &UserId) -> Result<bool> {
        let mut tx = self.write_pool.begin().await?;
        let result = sqlx::query!(
            r#"
            UPDATE user_device_certs
            SET revoked_at = CURRENT_TIMESTAMP
            WHERE id = $1 AND user_id = $2 AND revoked_at IS NULL
            "#,
            id as _,
            user_id as _,
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM user_device_push_tokens WHERE device_id = $1 AND user_id = $2",
            id as _,
            user_id as _,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(result.rows_affected() > 0)
    }
}
