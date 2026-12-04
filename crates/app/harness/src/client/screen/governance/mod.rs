//! The Governance page built from the accounts snapshot, the sync status and
//! the clock.
//!
//! Each signed-in instance's sync line, the key it offers, what it holds and
//! the actions it offers, and a session's rules in force with the governor's
//! recent decisions (`session_governance`). The plain models are
//! `systemprompt_screens::governance` and
//! `systemprompt_models::session::governance`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod instance;

use chrono::{DateTime, Utc};
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{KeyFingerprint, SyncCounts, SyncErrorKind, SyncStatus};
pub use systemprompt_models::session::governance::{
    AppliedRule, DecisionRecord, GovernorDecision, LastDecision, PolicySource, RuleLayer, Ruling,
    SessionGovernance, session_governance,
};
pub use systemprompt_models::session::time::{Ago, ago};
pub use systemprompt_screens::governance::{
    Fix, InstanceAction, InstanceName, SyncFailure, SyncLine, fix,
};

pub use instance::{Inputs, InstanceModel, display_name, host, instances, short_fingerprint};

/// A signing key the instance offers, beside the one pinned, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyTrust {
    pub offered: KeyFingerprint,
    pub pinned: Option<KeyFingerprint>,
}

#[must_use]
pub const fn sync_failure(kind: SyncErrorKind) -> SyncFailure {
    match kind {
        SyncErrorKind::Unreachable => SyncFailure::Unreachable,
        SyncErrorKind::RateLimited => SyncFailure::RateLimited,
        SyncErrorKind::Refused => SyncFailure::Refused,
        SyncErrorKind::KeyChanged => SyncFailure::KeyChanged,
        SyncErrorKind::BadSignature => SyncFailure::BadSignature,
        SyncErrorKind::Stale => SyncFailure::Stale,
        SyncErrorKind::Invalid => SyncFailure::Invalid,
        SyncErrorKind::Insecure => SyncFailure::Insecure,
        SyncErrorKind::Service => SyncFailure::Service,
        SyncErrorKind::HarnessHostWithheld => SyncFailure::HarnessHostWithheld,
        SyncErrorKind::HarnessNotEnabledForUser => SyncFailure::HarnessNotEnabledForUser,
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
