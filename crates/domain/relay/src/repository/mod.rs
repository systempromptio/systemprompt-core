//! [`crate::store::RelayStore`] over Postgres, with compile-time checked
//! queries, and the change hint's `NOTIFY` and listener.
//!
//! Device creation locks the owner's `users` row for the transaction, so two
//! concurrent pairings cannot both slip under the per-person device limit,
//! and a claim locks its pairing row, so a token is redeemed once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod hint;
mod mobile;
mod pairings;
mod rows;

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_identifiers::UserId;

pub use hint::{listen_hints, publish_hint};

use rows::{
    DeviceRow, NewDevice, corrupt, count_live_devices, find_live_peer, insert_device, lock_user,
};

use crate::credential::CredentialHash;
use crate::ids::{PeerKind, RelayDeviceId};
use crate::store::{
    ClaimOutcome, DesktopRegistration, DeviceRecord, NewPairing, PairingOutcome, PhoneClaim,
    RegisterOutcome, RelayStore, RelayStoreError, RevokeOutcome, RevokedDevice,
};

/// The relay's storage over one Postgres pool.
#[derive(Debug, Clone)]
pub struct PgRelayStore {
    pool: Arc<PgPool>,
}

impl PgRelayStore {
    #[must_use]
    pub const fn new(pool: Arc<PgPool>) -> Self {
        Self { pool }
    }

    #[must_use]
    pub fn pool(&self) -> Arc<PgPool> {
        Arc::clone(&self.pool)
    }
}

#[async_trait]
impl RelayStore for PgRelayStore {
    async fn register_desktop(
        &self,
        registration: &DesktopRegistration,
    ) -> Result<RegisterOutcome, RelayStoreError> {
        let mut tx = self.pool.begin().await?;
        if !lock_user(&mut tx, &registration.user).await? {
            return Ok(RegisterOutcome::UnknownUser);
        }
        if let Some(existing) =
            find_live_peer(&mut tx, &registration.user, registration.peer).await?
        {
            if existing.kind != PeerKind::Desktop {
                return Ok(RegisterOutcome::PeerTaken);
            }
            sqlx::query!(
                "UPDATE relay_devices SET last_seen_at = $2 WHERE id = $1",
                existing.id as _,
                registration.now
            )
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            return Ok(RegisterOutcome::Registered(existing));
        }
        if count_live_devices(&mut tx, &registration.user).await?
            >= i64::from(registration.max_devices)
        {
            return Ok(RegisterOutcome::DeviceLimit);
        }
        let device = insert_device(
            &mut tx,
            &NewDevice {
                id: RelayDeviceId::generate(),
                user: &registration.user,
                kind: PeerKind::Desktop,
                peer: registration.peer,
                name: "",
                credential: None,
                now: registration.now,
            },
        )
        .await?;
        tx.commit().await?;
        Ok(RegisterOutcome::Registered(device))
    }

    async fn count_open_pairings(
        &self,
        user: &UserId,
        now: DateTime<Utc>,
    ) -> Result<i64, RelayStoreError> {
        let count = sqlx::query_scalar!(
            "SELECT COUNT(*) FROM relay_pairings
             WHERE user_id = $1 AND claimed_at IS NULL AND expires_at > $2",
            user.as_str(),
            now
        )
        .fetch_one(&*self.pool)
        .await?;
        Ok(count.unwrap_or(0))
    }

    async fn insert_pairing(
        &self,
        pairing: &NewPairing,
        max_open: u32,
    ) -> Result<PairingOutcome, RelayStoreError> {
        pairings::insert(&self.pool, pairing, max_open).await
    }

    async fn claim_pairing(&self, claim: &PhoneClaim) -> Result<ClaimOutcome, RelayStoreError> {
        pairings::claim(&self.pool, claim).await
    }

    async fn find_phone_by_credential(
        &self,
        credential: &CredentialHash,
    ) -> Result<Option<DeviceRecord>, RelayStoreError> {
        let row = sqlx::query_as!(
            DeviceRow,
            "SELECT id, user_id AS owner, kind, peer_id, name, created_at, last_seen_at, revoked_at
             FROM relay_devices
             WHERE credential_hash = $1 AND kind = 'phone' AND revoked_at IS NULL",
            credential.as_str()
        )
        .fetch_optional(&*self.pool)
        .await?;
        row.map(DeviceRecord::try_from).transpose()
    }

    async fn list_devices(&self, user: &UserId) -> Result<Vec<DeviceRecord>, RelayStoreError> {
        let rows = sqlx::query_as!(
            DeviceRow,
            "SELECT id, user_id AS owner, kind, peer_id, name, created_at, last_seen_at, revoked_at
             FROM relay_devices
             WHERE user_id = $1 AND revoked_at IS NULL
             ORDER BY created_at, id",
            user.as_str()
        )
        .fetch_all(&*self.pool)
        .await?;
        rows.into_iter().map(DeviceRecord::try_from).collect()
    }

    async fn revoke_device(
        &self,
        user: &UserId,
        device: RelayDeviceId,
        now: DateTime<Utc>,
    ) -> Result<RevokeOutcome, RelayStoreError> {
        pairings::revoke(&self.pool, user, device, now).await
    }

    async fn list_revoked_since(
        &self,
        since: DateTime<Utc>,
    ) -> Result<Vec<RevokedDevice>, RelayStoreError> {
        let rows = sqlx::query!(
            "SELECT id, user_id, revoked_at FROM relay_devices
             WHERE revoked_at > $1 ORDER BY revoked_at",
            since
        )
        .fetch_all(&*self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(RevokedDevice {
                    device: row.id.parse().map_err(corrupt("relay_devices.id"))?,
                    user: UserId::new(row.user_id),
                    revoked_at: row
                        .revoked_at
                        .ok_or(RelayStoreError::Corrupt("relay_devices.revoked_at"))?,
                })
            })
            .collect()
    }

    async fn touch_device(
        &self,
        device: RelayDeviceId,
        now: DateTime<Utc>,
    ) -> Result<(), RelayStoreError> {
        sqlx::query!(
            "UPDATE relay_devices SET last_seen_at = $2 WHERE id = $1",
            device.to_string(),
            now
        )
        .execute(&*self.pool)
        .await?;
        Ok(())
    }

    async fn delete_expired_pairings(&self, before: DateTime<Utc>) -> Result<u64, RelayStoreError> {
        let done = sqlx::query!("DELETE FROM relay_pairings WHERE expires_at < $1", before)
            .execute(&*self.pool)
            .await?;
        Ok(done.rows_affected())
    }
}
