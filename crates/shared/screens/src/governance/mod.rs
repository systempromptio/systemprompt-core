//! The Governance page's models: an instance's name and sync line, the
//! actions its row offers, the fix for a failed sync, and a session's rules
//! in force with the governor's recent decisions.
//!
//! [`unusable`] (and [`SyncLine::unusable`]) says when a failed sync means
//! the instance will not work at all, which puts a client's sign-in gate over
//! its window until the instance answers again: out of reach, refusing the
//! credential, insecure, serving no harness host or none for this account, or
//! answering with a bad signature. A rate limit, a changed key (which has its
//! own review), a stale or invalid answer and a failed apply leave the window
//! as it is: the instance still answers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod session;

use chrono::{DateTime, Utc};

use crate::states::{ScreenState, ScreenStates};

pub use session::{
    AppliedRule, DecisionRecord, GovernorDecision, LastDecision, PolicySource, RuleLayer, Ruling,
    SessionGovernance, session_governance,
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
///
/// As a screen state, `Waiting` and `Syncing` load; a signed-out instance or
/// a refused sign-in is denied; an unreachable instance is offline; an
/// instance with no sync, or whose answer was stale, shows stale holdings;
/// an inactive instance is drawn as it is, ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncLine {
    SignedOut,
    Inactive,
    NoSync,
    Waiting,
    Syncing,
    Synced { ago: Ago },
    Failed { kind: SyncFailure, ago: Ago },
}

impl SyncLine {
    #[must_use]
    pub const fn live(&self) -> bool {
        matches!(self, Self::Syncing)
    }

    #[must_use]
    pub const fn unusable(&self) -> bool {
        matches!(self, Self::Failed { kind, .. } if unusable(*kind))
    }

    #[must_use]
    pub const fn failure(&self) -> Option<SyncFailure> {
        match self {
            Self::Failed { kind, .. } => Some(*kind),
            _ => None,
        }
    }
}

/// Why a sync failed, reduced to what the page tells the person.
///
/// The instance unreachable or rate limiting, the sign-in refused, the signing
/// key changed, a bad signature, a stale or invalid answer, the secure store
/// shut, the apply step failed, the instance serving no harness host, or
/// serving one this account is not enabled for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyncFailure {
    Unreachable,
    RateLimited,
    Refused,
    KeyChanged,
    BadSignature,
    Stale,
    Invalid,
    Insecure,
    Service,
    HarnessHostWithheld,
    HarnessNotEnabledForUser,
}

/// How an instance is named: its label, or its host when it has none, or
/// both when another instance has the same label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceName {
    Label(String),
    Host(String),
    LabelAndHost { label: String, host: String },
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
pub const fn fix(kind: SyncFailure) -> Fix {
    match kind {
        SyncFailure::Unreachable | SyncFailure::RateLimited => Fix::Wait,
        SyncFailure::Refused => Fix::SignIn,
        SyncFailure::KeyChanged => Fix::ReviewKey,
        SyncFailure::BadSignature
        | SyncFailure::Stale
        | SyncFailure::Invalid
        | SyncFailure::HarnessHostWithheld
        | SyncFailure::HarnessNotEnabledForUser => Fix::AskAdministrator,
        SyncFailure::Insecure | SyncFailure::Service => Fix::SyncNow,
    }
}

#[must_use]
pub const fn unusable(kind: SyncFailure) -> bool {
    matches!(
        kind,
        SyncFailure::Unreachable
            | SyncFailure::Refused
            | SyncFailure::BadSignature
            | SyncFailure::Insecure
            | SyncFailure::HarnessHostWithheld
            | SyncFailure::HarnessNotEnabledForUser
    )
}

impl ScreenStates for SyncLine {
    const STATES: &'static [ScreenState] = &[
        ScreenState::Loading,
        ScreenState::Offline,
        ScreenState::Stale,
        ScreenState::Error,
        ScreenState::Denied,
        ScreenState::Ready,
    ];

    fn screen_state(&self) -> ScreenState {
        match self {
            Self::Waiting | Self::Syncing => ScreenState::Loading,
            Self::SignedOut
            | Self::Failed {
                kind: SyncFailure::Refused | SyncFailure::HarnessNotEnabledForUser,
                ..
            } => ScreenState::Denied,
            Self::Failed {
                kind: SyncFailure::Unreachable,
                ..
            } => ScreenState::Offline,
            Self::NoSync
            | Self::Failed {
                kind: SyncFailure::Stale,
                ..
            } => ScreenState::Stale,
            Self::Failed { .. } => ScreenState::Error,
            Self::Inactive | Self::Synced { .. } => ScreenState::Ready,
        }
    }
}
