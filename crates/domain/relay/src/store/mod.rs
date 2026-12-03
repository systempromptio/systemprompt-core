//! The relay's storage port: devices, pairings and, through its
//! [`MobileAuthStore`] supertrait, the mobile sign-in.
//!
//! The server runs over [`crate::repository::PgRelayStore`]; the trait is the
//! seam the test suites use to run the relay over an in-memory store. Every
//! comparison against "now" takes it as an argument, so expiry follows the
//! injected clock.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod mobile;
mod types;

use std::fmt::Debug;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_identifiers::UserId;

pub use mobile::{
    CodeRedemption, DecisionOutcome, GrantDecision, GrantOutcome, MobileAccount, MobileAuthStore,
    NewGrant, RedeemOutcome,
};
pub use types::{
    ClaimOutcome, DesktopRegistration, NewPairing, PairingOutcome, PhoneClaim, RegisterOutcome,
    RevokeOutcome, RevokedDevice,
};

use crate::credential::CredentialHash;
use crate::ids::{PeerId, PeerKind, RelayDeviceId};

/// A failure of the relay's storage.
#[derive(Debug, thiserror::Error)]
pub enum RelayStoreError {
    #[error("relay store query failed")]
    Database(#[from] sqlx::Error),
    #[error("relay store row is invalid: {0}")]
    Corrupt(&'static str),
}

/// One device row as the store returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRecord {
    pub id: RelayDeviceId,
    pub user: UserId,
    pub kind: PeerKind,
    pub peer: PeerId,
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// The relay's storage: devices, pairings and revocations. `#[async_trait]`
/// because the relay holds it as an `Arc<dyn RelayStore>` (Postgres in
/// production, memory in tests).
#[async_trait]
pub trait RelayStore: MobileAuthStore + Send + Sync + Debug {
    async fn register_desktop(
        &self,
        registration: &DesktopRegistration,
    ) -> Result<RegisterOutcome, RelayStoreError>;

    async fn count_open_pairings(
        &self,
        user: &UserId,
        now: DateTime<Utc>,
    ) -> Result<i64, RelayStoreError>;

    async fn insert_pairing(
        &self,
        pairing: &NewPairing,
        max_open: u32,
    ) -> Result<PairingOutcome, RelayStoreError>;

    async fn claim_pairing(&self, claim: &PhoneClaim) -> Result<ClaimOutcome, RelayStoreError>;

    async fn find_phone_by_credential(
        &self,
        credential: &CredentialHash,
    ) -> Result<Option<DeviceRecord>, RelayStoreError>;

    async fn list_devices(&self, user: &UserId) -> Result<Vec<DeviceRecord>, RelayStoreError>;

    async fn revoke_device(
        &self,
        user: &UserId,
        device: RelayDeviceId,
        now: DateTime<Utc>,
    ) -> Result<RevokeOutcome, RelayStoreError>;

    async fn list_revoked_since(
        &self,
        since: DateTime<Utc>,
    ) -> Result<Vec<RevokedDevice>, RelayStoreError>;

    async fn touch_device(
        &self,
        device: RelayDeviceId,
        now: DateTime<Utc>,
    ) -> Result<(), RelayStoreError>;

    async fn delete_expired_pairings(&self, before: DateTime<Utc>) -> Result<u64, RelayStoreError>;
}
