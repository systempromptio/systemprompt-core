//! The Governance page: each signed-in instance's sync line, the key it
//! offers, what it holds and the actions it offers, derived from the accounts
//! snapshot, the sync status and the clock.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod instance;

use chrono::{DateTime, Utc};
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{KeyFingerprint, SyncCounts, SyncErrorKind, SyncStatus};

pub use instance::{
    Inputs, InstanceModel, InstanceName, display_name, host, instances, short_fingerprint,
};

/// How long ago something happened, to the unit the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ago {
    JustNow,
    Minutes(u32),
    Hours(u32),
    Days(u32),
}

#[must_use]
pub fn ago(at: DateTime<Utc>, now: DateTime<Utc>) -> Ago {
    let seconds = (now - at).num_seconds().max(0);
    let whole = |value: i64| u32::try_from(value).unwrap_or(u32::MAX);
    match seconds {
        0..60 => Ago::JustNow,
        60..3_600 => Ago::Minutes(whole(seconds / 60)),
        3_600..86_400 => Ago::Hours(whole(seconds / 3_600)),
        _ => Ago::Days(whole(seconds / 86_400)),
    }
}

/// An instance's sync as its row shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncLine {
    SignedOut,
    Inactive,
    NoSync,
    Waiting,
    Syncing,
    Synced { ago: Ago },
    Failed { kind: SyncErrorKind, ago: Ago },
}

impl SyncLine {
    #[must_use]
    pub const fn live(&self) -> bool {
        matches!(self, Self::Syncing)
    }

    #[must_use]
    pub const fn failure(&self) -> Option<SyncErrorKind> {
        match self {
            Self::Failed { kind, .. } => Some(*kind),
            _ => None,
        }
    }
}

/// A signing key the instance offers, beside the one pinned, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyTrust {
    pub offered: KeyFingerprint,
    pub pinned: Option<KeyFingerprint>,
}

/// An action an instance's row offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceAction {
    Trust,
    SyncNow,
    MakeActive,
    SignIn,
    SignOut,
    Remove,
}

/// What the person can do about a failed sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    SyncNow,
    SignIn,
    ReviewKey,
    Wait,
    AskAdministrator,
}

#[must_use]
pub const fn fix(kind: SyncErrorKind) -> Fix {
    match kind {
        SyncErrorKind::Unreachable | SyncErrorKind::RateLimited => Fix::Wait,
        SyncErrorKind::Refused => Fix::SignIn,
        SyncErrorKind::KeyChanged => Fix::ReviewKey,
        SyncErrorKind::BadSignature | SyncErrorKind::Stale | SyncErrorKind::Invalid => {
            Fix::AskAdministrator
        },
        SyncErrorKind::Insecure | SyncErrorKind::Service => Fix::SyncNow,
    }
}

/// The last completed sync, kept so an instance's holdings survive a later
/// attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastSynced {
    pub account: AccountId,
    pub at: DateTime<Utc>,
    pub counts: SyncCounts,
}

#[must_use]
pub fn remember_synced(previous: Option<LastSynced>, status: &SyncStatus) -> Option<LastSynced> {
    match status {
        SyncStatus::Synced {
            account,
            at,
            counts,
        } => Some(LastSynced {
            account: account.clone(),
            at: *at,
            counts: counts.clone(),
        }),
        _ => previous,
    }
}
