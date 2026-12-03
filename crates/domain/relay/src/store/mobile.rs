//! The mobile sign-in half of the storage port: consent grants, their
//! one-time codes, and the accounts a phone's token is issued for.
//!
//! A grant moves through three steps, each one locked transaction: insert
//! (the consent page is shown), decide (Allow or Deny), redeem (the phone
//! trades the code and its PKCE verifier for a device). Redeeming creates the
//! phone's device row in the same transaction, so a code yields at most one
//! device. A code presented again revokes the device its first use created,
//! since only a leaked code is presented twice.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use systemprompt_identifiers::UserId;

use super::{DeviceRecord, RelayStoreError};
use crate::credential::CredentialHash;
use crate::ids::{MobileGrantId, PeerId, RelayDeviceId};

/// A signed-in, active person: who a phone's token is issued for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobileAccount {
    pub user: UserId,
    pub name: String,
    pub email: String,
    pub roles: Vec<String>,
}

/// A consent the page is about to show.
#[derive(Debug, Clone)]
pub struct NewGrant {
    pub id: MobileGrantId,
    pub user: UserId,
    pub request: CredentialHash,
    pub challenge: String,
    pub state: String,
    pub device_name: String,
    pub now: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub max_open: u32,
}

/// What storing a consent came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantOutcome {
    Inserted,
    TooMany,
    UnknownUser,
}

/// Allow carries the hash of the code it issues and that code's expiry; Deny
/// carries neither.
#[derive(Debug, Clone)]
pub struct GrantDecision {
    pub request: CredentialHash,
    pub user: UserId,
    pub code: Option<(CredentialHash, DateTime<Utc>)>,
    pub now: DateTime<Utc>,
}

/// What a decision came to; the `state` is echoed to the callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionOutcome {
    Approved { state: String },
    Denied { state: String },
    Unknown,
    Expired,
    Decided,
}

/// A phone trading a code, with the S256 of the verifier it presented.
#[derive(Debug, Clone)]
pub struct CodeRedemption {
    pub code: CredentialHash,
    pub challenge: String,
    pub device: RelayDeviceId,
    pub peer: PeerId,
    pub credential: CredentialHash,
    pub now: DateTime<Utc>,
    pub max_devices: u32,
}

/// What a redemption came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedeemOutcome {
    SignedIn {
        device: DeviceRecord,
        account: MobileAccount,
        replaced: Option<RelayDeviceId>,
    },
    Unknown,
    Used {
        user: UserId,
        revoked: Option<RelayDeviceId>,
    },
    Expired,
    Mismatch,
    UnknownUser,
    DeviceLimit,
    PeerTaken,
}

/// The mobile sign-in storage. `#[async_trait]` because it is reached
/// through `dyn RelayStore`, its supertrait's object.
#[async_trait]
pub trait MobileAuthStore: Send + Sync {
    async fn insert_grant(&self, grant: &NewGrant) -> Result<GrantOutcome, RelayStoreError>;

    async fn decide_grant(
        &self,
        decision: &GrantDecision,
    ) -> Result<DecisionOutcome, RelayStoreError>;

    async fn redeem_code(
        &self,
        redemption: &CodeRedemption,
    ) -> Result<RedeemOutcome, RelayStoreError>;

    async fn find_account(&self, user: &UserId) -> Result<Option<MobileAccount>, RelayStoreError>;

    async fn delete_expired_grants(&self, before: DateTime<Utc>) -> Result<u64, RelayStoreError>;
}
