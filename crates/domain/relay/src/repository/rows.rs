//! Row mapping and the transaction steps the store composes.
//!
//! The steps lock the owner, count live devices, find a live peer and insert
//! a device. The owner lock is a transaction-scoped advisory lock keyed on the
//! person, not a row lock on `users`: that table belongs to the users domain,
//! and whether the person may hold a device is the entry layer's question,
//! asked through `systemprompt-users` before the store is called.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use sqlx::{Postgres, Transaction};
use systemprompt_identifiers::UserId;

use crate::credential::CredentialHash;
use crate::ids::{PeerId, PeerKind, RelayDeviceId, RelayIdError, parse_peer_id};
use crate::store::{DeviceRecord, RelayStoreError};

pub(super) struct DeviceRow {
    pub(super) id: String,
    pub(super) owner: String,
    pub(super) kind: String,
    pub(super) peer_id: String,
    pub(super) name: String,
    pub(super) created_at: DateTime<Utc>,
    pub(super) last_seen_at: Option<DateTime<Utc>>,
    pub(super) revoked_at: Option<DateTime<Utc>>,
}

impl TryFrom<DeviceRow> for DeviceRecord {
    type Error = RelayStoreError;

    fn try_from(row: DeviceRow) -> Result<Self, RelayStoreError> {
        Ok(Self {
            id: row.id.parse().map_err(corrupt("relay_devices.id"))?,
            user: UserId::new(row.owner),
            kind: row.kind.parse().map_err(corrupt("relay_devices.kind"))?,
            peer: parse_peer_id(&row.peer_id).map_err(corrupt("relay_devices.peer_id"))?,
            name: row.name,
            created_at: row.created_at,
            last_seen_at: row.last_seen_at,
            revoked_at: row.revoked_at,
        })
    }
}

pub(super) fn corrupt(column: &'static str) -> impl FnOnce(RelayIdError) -> RelayStoreError {
    move |error| {
        tracing::error!(%error, column, "relay row is invalid");
        RelayStoreError::Corrupt(column)
    }
}

pub(super) struct NewDevice<'a> {
    pub(super) id: RelayDeviceId,
    pub(super) user: &'a UserId,
    pub(super) kind: PeerKind,
    pub(super) peer: PeerId,
    pub(super) name: &'a str,
    pub(super) credential: Option<&'a CredentialHash>,
    pub(super) now: DateTime<Utc>,
}

const OWNER_LOCK_PREFIX: &str = "relay-owner:";

pub(super) async fn lock_owner(
    tx: &mut Transaction<'_, Postgres>,
    user: &UserId,
) -> Result<(), RelayStoreError> {
    let key = format!("{OWNER_LOCK_PREFIX}{user}");
    sqlx::query_scalar!(
        r#"SELECT 1 AS "locked!" FROM pg_advisory_xact_lock(hashtextextended($1, 0))"#,
        key
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(())
}

pub(super) async fn count_live_devices(
    tx: &mut Transaction<'_, Postgres>,
    user: &UserId,
) -> Result<i64, RelayStoreError> {
    let count = sqlx::query_scalar!(
        "SELECT COUNT(*) FROM relay_devices WHERE user_id = $1 AND revoked_at IS NULL",
        user.as_str()
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(count.unwrap_or(0))
}

pub(super) async fn find_live_peer(
    tx: &mut Transaction<'_, Postgres>,
    user: &UserId,
    peer: PeerId,
) -> Result<Option<DeviceRecord>, RelayStoreError> {
    let row = sqlx::query_as!(
        DeviceRow,
        "SELECT id, user_id AS owner, kind, peer_id, name, created_at, last_seen_at, revoked_at
         FROM relay_devices
         WHERE user_id = $1 AND peer_id = $2 AND revoked_at IS NULL",
        user.as_str(),
        peer.to_hex()
    )
    .fetch_optional(&mut **tx)
    .await?;
    row.map(DeviceRecord::try_from).transpose()
}

pub(super) async fn insert_device(
    tx: &mut Transaction<'_, Postgres>,
    device: &NewDevice<'_>,
) -> Result<DeviceRecord, RelayStoreError> {
    sqlx::query!(
        "INSERT INTO relay_devices
             (id, user_id, kind, peer_id, name, credential_hash, created_at, last_seen_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        device.id as _,
        device.user.as_str(),
        device.kind.as_str(),
        device.peer.to_hex(),
        device.name,
        device.credential.map(CredentialHash::as_str),
        device.now
    )
    .execute(&mut **tx)
    .await?;
    Ok(DeviceRecord {
        id: device.id,
        user: device.user.clone(),
        kind: device.kind,
        peer: device.peer,
        name: device.name.to_owned(),
        created_at: device.now,
        last_seen_at: Some(device.now),
        revoked_at: None,
    })
}

pub(super) async fn revoke_live(
    tx: &mut Transaction<'_, Postgres>,
    device: RelayDeviceId,
    now: DateTime<Utc>,
) -> Result<bool, RelayStoreError> {
    let done = sqlx::query!(
        "UPDATE relay_devices SET revoked_at = $2 WHERE id = $1 AND revoked_at IS NULL",
        device.to_string(),
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(done.rows_affected() == 1)
}
