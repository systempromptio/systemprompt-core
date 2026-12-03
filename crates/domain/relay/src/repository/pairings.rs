//! The pairing steps and device revocation, each one transaction.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use systemprompt_identifiers::UserId;

use super::rows::{
    NewDevice, corrupt, count_live_devices, find_live_peer, insert_device, lock_user,
};
use crate::ids::{PairingId, PeerKind, RelayDeviceId};
use crate::store::{
    ClaimOutcome, NewPairing, PairingOutcome, PhoneClaim, RelayStoreError, RevokeOutcome,
};

pub(super) async fn insert(
    pool: &PgPool,
    pairing: &NewPairing,
    max_open: u32,
) -> Result<PairingOutcome, RelayStoreError> {
    let mut tx = pool.begin().await?;
    if !lock_user(&mut tx, &pairing.user).await? {
        return Ok(PairingOutcome::UnknownUser);
    }
    let open = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM relay_pairings
         WHERE user_id = $1 AND claimed_at IS NULL AND expires_at > $2",
        pairing.user.as_str(),
        pairing.created_at
    )
    .fetch_one(&mut *tx)
    .await?
    .unwrap_or(0);
    if open >= i64::from(max_open) {
        return Ok(PairingOutcome::TooMany);
    }
    sqlx::query!(
        "INSERT INTO relay_pairings (id, user_id, token_hash, created_at, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
        pairing.id as _,
        pairing.user.as_str(),
        pairing.token.as_str(),
        pairing.created_at,
        pairing.expires_at
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(PairingOutcome::Inserted)
}

pub(super) async fn claim(
    pool: &PgPool,
    claim: &PhoneClaim,
) -> Result<ClaimOutcome, RelayStoreError> {
    let mut tx = pool.begin().await?;
    let pairing = sqlx::query!(
        "SELECT id, user_id, expires_at, claimed_at FROM relay_pairings
         WHERE token_hash = $1 FOR UPDATE",
        claim.token.as_str()
    )
    .fetch_optional(&mut *tx)
    .await?;
    let Some(pairing) = pairing else {
        return Ok(ClaimOutcome::Unknown);
    };
    if pairing.claimed_at.is_some() {
        return Ok(ClaimOutcome::Used);
    }
    if pairing.expires_at <= claim.now {
        return Ok(ClaimOutcome::Expired);
    }
    let id: PairingId = pairing.id.parse().map_err(corrupt("relay_pairings.id"))?;
    let user = UserId::new(pairing.user_id);
    if !lock_user(&mut tx, &user).await? {
        return Ok(ClaimOutcome::Unknown);
    }
    if find_live_peer(&mut tx, &user, claim.peer).await?.is_some() {
        return Ok(ClaimOutcome::PeerTaken);
    }
    if count_live_devices(&mut tx, &user).await? >= i64::from(claim.max_devices) {
        return Ok(ClaimOutcome::DeviceLimit);
    }
    let device = insert_device(
        &mut tx,
        &NewDevice {
            id: claim.device,
            user: &user,
            kind: PeerKind::Phone,
            peer: claim.peer,
            name: &claim.name,
            credential: Some(&claim.credential),
            now: claim.now,
        },
    )
    .await?;
    sqlx::query!(
        "UPDATE relay_pairings SET claimed_at = $2, device_id = $3 WHERE id = $1",
        id as _,
        claim.now,
        claim.device.to_string()
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ClaimOutcome::Claimed {
        device,
        pairing: id,
    })
}

pub(super) async fn revoke(
    pool: &PgPool,
    user: &UserId,
    device: RelayDeviceId,
    now: DateTime<Utc>,
) -> Result<RevokeOutcome, RelayStoreError> {
    let done = sqlx::query!(
        "UPDATE relay_devices SET revoked_at = $3
         WHERE id = $1 AND user_id = $2 AND kind = 'phone' AND revoked_at IS NULL",
        device.to_string(),
        user.as_str(),
        now
    )
    .execute(pool)
    .await?;
    if done.rows_affected() == 1 {
        return Ok(RevokeOutcome::Revoked);
    }
    let desktop = sqlx::query_scalar!(
        "SELECT id FROM relay_devices
         WHERE id = $1 AND user_id = $2 AND kind = 'desktop' AND revoked_at IS NULL",
        device.to_string(),
        user.as_str()
    )
    .fetch_optional(pool)
    .await?;
    Ok(if desktop.is_some() {
        RevokeOutcome::Desktop
    } else {
        RevokeOutcome::NotFound
    })
}
