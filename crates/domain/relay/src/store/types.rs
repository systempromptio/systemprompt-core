//! The inputs and outcomes of the relay store's device and pairing steps.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::UserId;

use super::DeviceRecord;
use crate::credential::CredentialHash;
use crate::ids::{PairingId, PeerId, RelayDeviceId};

/// A desktop's socket asking for its device row.
#[derive(Debug, Clone)]
pub struct DesktopRegistration {
    pub user: UserId,
    pub peer: PeerId,
    pub now: DateTime<Utc>,
    pub max_devices: u32,
}

/// What registering a desktop came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterOutcome {
    Registered(DeviceRecord),
    DeviceLimit,
    PeerTaken,
    UnknownUser,
}

/// A pairing token to store, by its hash.
#[derive(Debug, Clone)]
pub struct NewPairing {
    pub id: PairingId,
    pub user: UserId,
    pub token: CredentialHash,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// A phone redeeming a pairing token.
#[derive(Debug, Clone)]
pub struct PhoneClaim {
    pub token: CredentialHash,
    pub device: RelayDeviceId,
    pub peer: PeerId,
    pub name: String,
    pub credential: CredentialHash,
    pub now: DateTime<Utc>,
    pub max_devices: u32,
}

/// What a pairing claim came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimOutcome {
    Claimed {
        device: DeviceRecord,
        pairing: PairingId,
    },
    Unknown,
    Used,
    Expired,
    DeviceLimit,
    PeerTaken,
}

/// What storing a pairing token came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingOutcome {
    Inserted,
    TooMany,
    UnknownUser,
}

/// What revoking a device came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeOutcome {
    Revoked,
    Desktop,
    NotFound,
}

/// A device revoked by any path, for the sweeper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokedDevice {
    pub device: RelayDeviceId,
    pub user: UserId,
    pub revoked_at: DateTime<Utc>,
}
