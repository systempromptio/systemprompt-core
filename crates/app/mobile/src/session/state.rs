//! The session machine's state as the app reads it, and the change callback
//! it arrives through.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use systemprompt_harness::client::session as machine;
use systemprompt_identifiers::{PhoneFeatureId, UserId};

use crate::appearance::Appearance;
use crate::features::{self, FeatureAdmission, FeatureFault, FeaturePhase};
use crate::sign_in::{InstanceFacts, SignOutReason};

/// Who is signed in, as the instance knows them. Its `Debug` names whether an
/// email is known, never the email, so no log line carries it.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct SessionUser {
    pub user_id: Option<UserId>,
    pub display_name: Option<String>,
    pub email: Option<String>,
}

impl std::fmt::Debug for SessionUser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionUser")
            .field("user_id", &self.user_id)
            .field("display_name", &self.display_name.is_some())
            .field("email", &self.email.is_some())
            .finish()
    }
}

/// The trust of the instance's manifest key, by fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum KeyTrust {
    Checking,
    Prompt { offered: String },
    Trusted { pinned: String },
    Changed { pinned: String, offered: String },
}

/// Why the manifest sync stopped.
///
/// `ManagedKeyMismatch` is a manifest signed
/// by a key other than the one the managed configuration pins: nothing on
/// the device can trust it, so the app shows a sync that failed with this
/// cause and never the trust step.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SyncStop {
    AwaitingKeyTrust,
    KeyChanged,
    ManagedKeyMismatch,
    SignedOut,
    BuildRefused { missing: Vec<PhoneFeatureId> },
}

/// Why the last manifest sync failed.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SyncFault {
    Unreachable,
    SignatureInvalid,
    Incompatible,
    Refused,
    Modes { fault: FeatureFault },
    PinUnreadable,
    PinUnwritable,
}

/// The manifest sync.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SyncState {
    NotStarted,
    Syncing,
    Synced {
        at: SystemTime,
        etag: Option<String>,
    },
    Stopped {
        stop: SyncStop,
    },
    Failed {
        fault: SyncFault,
        last_synced: Option<SystemTime>,
    },
}

/// What became of the person's UI session when the session ended: none was
/// held, the instance acknowledged the sign-out (no proof of revocation), or
/// it was only wiped on this phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PersonEnded {
    NotHeld,
    Acknowledged,
    LocalOnly,
}

/// Whether this phone holds the person's UI session: none was opened, it is
/// held, or it ended (refused, or signed out) and needs a new browser sign-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PersonSessionState {
    Absent,
    Held,
    Ended,
}

/// How the session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct SignedOut {
    pub reason: SignOutReason,
    pub credential_removed: bool,
    pub push_token_revoked: bool,
    pub person: PersonEnded,
}

impl From<machine::PersonEnded> for PersonEnded {
    fn from(ended: machine::PersonEnded) -> Self {
        match ended {
            machine::PersonEnded::NotHeld => Self::NotHeld,
            machine::PersonEnded::Acknowledged => Self::Acknowledged,
            machine::PersonEnded::LocalOnly => Self::LocalOnly,
        }
    }
}

/// The session machine's state with the instance's appearance.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SessionSnapshot {
    pub phase: FeaturePhase,
    pub instance: InstanceFacts,
    pub user: Option<SessionUser>,
    pub trust: KeyTrust,
    pub sync: SyncState,
    pub features: Option<FeatureAdmission>,
    pub signed_out: Option<SignedOut>,
    pub appearance: Appearance,
}

/// Receives every session state, the current one first, on a runtime worker
/// thread. It hands the state to the UI thread and returns.
#[uniffi::export(with_foreign)]
pub trait SessionListener: Send + Sync {
    fn changed(&self, state: SessionSnapshot);
}

impl From<&machine::KeyTrust> for KeyTrust {
    fn from(trust: &machine::KeyTrust) -> Self {
        match trust {
            machine::KeyTrust::Checking => Self::Checking,
            machine::KeyTrust::Prompt { offered } => Self::Prompt {
                offered: offered.as_str().to_owned(),
            },
            machine::KeyTrust::Trusted { pinned } => Self::Trusted {
                pinned: pinned.as_str().to_owned(),
            },
            machine::KeyTrust::Changed { pinned, offered } => Self::Changed {
                pinned: pinned.as_str().to_owned(),
                offered: offered.as_str().to_owned(),
            },
        }
    }
}

impl From<&machine::SyncStop> for SyncStop {
    fn from(stop: &machine::SyncStop) -> Self {
        match stop {
            machine::SyncStop::AwaitingKeyTrust => Self::AwaitingKeyTrust,
            machine::SyncStop::KeyChanged => Self::KeyChanged,
            machine::SyncStop::ManagedKeyMismatch => Self::ManagedKeyMismatch,
            machine::SyncStop::SignedOut => Self::SignedOut,
            machine::SyncStop::BuildRefused { missing } => Self::BuildRefused {
                missing: missing.clone(),
            },
        }
    }
}

impl From<&machine::SyncFault> for SyncFault {
    fn from(fault: &machine::SyncFault) -> Self {
        match fault {
            machine::SyncFault::Unreachable => Self::Unreachable,
            machine::SyncFault::SignatureInvalid => Self::SignatureInvalid,
            machine::SyncFault::Incompatible => Self::Incompatible,
            machine::SyncFault::Refused => Self::Refused,
            machine::SyncFault::Modes(fault) => Self::Modes {
                fault: features::fault(fault),
            },
            machine::SyncFault::PinUnreadable => Self::PinUnreadable,
            machine::SyncFault::PinUnwritable => Self::PinUnwritable,
        }
    }
}

impl From<&machine::SyncState> for SyncState {
    fn from(sync: &machine::SyncState) -> Self {
        match sync {
            machine::SyncState::NotStarted => Self::NotStarted,
            machine::SyncState::Syncing => Self::Syncing,
            machine::SyncState::Synced { at, etag } => Self::Synced {
                at: SystemTime::from(*at),
                etag: etag.clone(),
            },
            machine::SyncState::Stopped(stop) => Self::Stopped {
                stop: SyncStop::from(stop),
            },
            machine::SyncState::Failed { fault, last_synced } => Self::Failed {
                fault: SyncFault::from(fault),
                last_synced: last_synced.map(SystemTime::from),
            },
        }
    }
}

impl SessionSnapshot {
    pub(crate) fn of(state: &machine::SessionState, appearance: Appearance) -> Self {
        Self {
            phase: features::phase(&state.phase),
            instance: InstanceFacts::from(&state.instance),
            user: state.user.as_ref().map(|user| SessionUser {
                user_id: user.user_id.clone(),
                display_name: user.display_name.clone(),
                email: user.email.clone(),
            }),
            trust: KeyTrust::from(&state.trust),
            sync: SyncState::from(&state.sync),
            features: state.features.as_ref().map(FeatureAdmission::of),
            signed_out: state.signed_out.map(|signed_out| SignedOut {
                reason: SignOutReason::from(signed_out.reason),
                credential_removed: signed_out.credential_removed,
                push_token_revoked: signed_out.push_token_revoked,
                person: PersonEnded::from(signed_out.person),
            }),
            appearance,
        }
    }
}
