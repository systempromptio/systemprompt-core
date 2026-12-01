//! What the session reports: who is signed in, the trust of the manifest key,
//! the sync, the admitted features and how the session ended, and the actions
//! it takes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.


use chrono::{DateTime, Utc};
use systemprompt_device::view::KeyFingerprint;
use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::manifest::PhoneFeature;

use crate::client::core::{Fault, Phase};
use crate::client::sign_in::InstanceFacts;


/// Why a session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignOutReason {
    UserSignedOut,
    CredentialRefused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionUser {
    pub user_id: Option<UserId>,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

/// The trust of the instance's manifest key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyTrust {
    Checking,
    Prompt {
        offered: KeyFingerprint,
    },
    Trusted {
        pinned: KeyFingerprint,
    },
    Changed {
        pinned: KeyFingerprint,
        offered: KeyFingerprint,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncStop {
    AwaitingKeyTrust,
    KeyChanged,
    ManagedKeyMismatch,
    SignedOut,
    BuildRefused { missing: Vec<PhoneFeature> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncFault {
    Unreachable,
    SignatureInvalid,
    Incompatible,
    Refused,
    Modes(Fault),
    PinUnreadable,
    PinUnwritable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncState {
    NotStarted,
    Syncing,
    Synced {
        at: DateTime<Utc>,
        etag: Option<String>,
    },
    Stopped(SyncStop),
    Failed {
        fault: SyncFault,
        last_synced: Option<DateTime<Utc>>,
    },
}

/// What the applied policy admits on this surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Features {
    pub admitted: Vec<PhoneFeature>,
    pub disabled: Vec<PhoneFeature>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignedOut {
    pub reason: SignOutReason,
    pub credential_removed: bool,
    pub push_token_revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    pub phase: Phase,
    pub instance: InstanceFacts,
    pub user: Option<SessionUser>,
    pub trust: KeyTrust,
    pub sync: SyncState,
    pub features: Option<Features>,
    pub signed_out: Option<SignedOut>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    AcceptKey,
    AcceptChangedKey,
    Sync,
    SignOut,
    Foreground,
    Background,
}
