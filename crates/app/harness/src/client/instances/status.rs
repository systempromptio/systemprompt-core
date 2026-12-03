//! What one instance's row says of it: signed in, signed out, its sign-in
//! lapsed, the person's session expired, unreachable, or this build below the
//! instance's version floor.
//!
//! The account snapshot says whether a credential is held; the ledger holds
//! the lapse; [`InstanceObservations`] carries what the host last learned by
//! probing each instance and of the person's session. A lapse wins over
//! everything (an ended person session reads as `PersonSessionExpired`), then
//! signed out, then the person's session, the version floor and reachability.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::hash::BuildHasher;

use chrono::{DateTime, TimeDelta, Utc};
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{AccountStatus, AccountView};

use super::ledger::{InstanceEntry, LapseReason};

pub const PERSON_WARNING_HOURS: i64 = 24;

/// The person's own session on an instance, which the device link brings.
///
/// `unavailable` where the instance gives none (or the account is signed
/// out), `ended` where it gives one and the account holds none, `on` while a
/// live session is held and `renewing` while it waits on a refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonSession {
    Unavailable,
    Ended,
    On { until: DateTime<Utc> },
    Renewing { until: DateTime<Utc> },
}

impl PersonSession {
    #[must_use]
    pub const fn until(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::On { until } | Self::Renewing { until } => Some(*until),
            Self::Unavailable | Self::Ended => None,
        }
    }

    #[must_use]
    pub fn observed(
        until: Option<DateTime<Utc>>,
        status: AccountStatus,
        now: DateTime<Utc>,
    ) -> Self {
        match (status, until) {
            (AccountStatus::SignedOut, _) | (_, None) => Self::Unavailable,
            (AccountStatus::SignedIn, Some(until)) if until <= now => Self::Ended,
            (AccountStatus::SignedIn, Some(until)) => Self::On { until },
        }
    }

    #[must_use]
    pub fn ends_soon(&self, now: DateTime<Utc>) -> bool {
        self.until()
            .is_some_and(|until| until - now <= TimeDelta::hours(PERSON_WARNING_HOURS))
    }
}

/// This build's version beside the oldest the instance still serves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionGap {
    pub floor: semver::Version,
    pub running: semver::Version,
}

/// How an instance last answered a probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceHealth {
    Reachable,
    Unreachable { since: DateTime<Utc> },
    BelowFloor(Box<VersionGap>),
}

/// What the host has learned of each instance beyond the account snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstanceObservations {
    pub health: HashMap<AccountId, InstanceHealth>,
    pub person: HashMap<AccountId, PersonSession>,
}

impl InstanceObservations {
    #[must_use]
    pub fn person(&self, account: &AccountId) -> PersonSession {
        self.person
            .get(account)
            .copied()
            .unwrap_or(PersonSession::Unavailable)
    }

    pub fn observe_people<S: BuildHasher>(
        &mut self,
        accounts: &[AccountView],
        until: &HashMap<AccountId, DateTime<Utc>, S>,
        now: DateTime<Utc>,
    ) {
        let observed: HashMap<AccountId, PersonSession> = accounts
            .iter()
            .map(|account| {
                let fresh =
                    PersonSession::observed(until.get(&account.id).copied(), account.status, now);
                let kept = match (self.person(&account.id), fresh) {
                    (
                        held @ PersonSession::Renewing { until: was },
                        PersonSession::On { until },
                    ) if was == until => held,
                    _ => fresh,
                };
                (account.id.clone(), kept)
            })
            .collect();
        self.person = observed;
    }
}

/// What one instance's row says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceStatus {
    SignedIn,
    SignedOut,
    SessionLapsed { reason: LapseReason },
    PersonSessionExpired,
    Unreachable { since: DateTime<Utc> },
    VersionTooOld(Box<VersionGap>),
}

impl InstanceStatus {
    #[must_use]
    pub const fn needs_sign_in(&self) -> bool {
        matches!(
            self,
            Self::SessionLapsed { .. } | Self::PersonSessionExpired
        )
    }

    #[must_use]
    pub const fn holds_credential(&self) -> bool {
        matches!(
            self,
            Self::SignedIn | Self::Unreachable { .. } | Self::VersionTooOld(_)
        )
    }
}

#[must_use]
pub fn instance_status(
    account: &AccountView,
    entry: Option<&InstanceEntry>,
    seen: &InstanceObservations,
) -> InstanceStatus {
    if let Some(lapse) = entry.and_then(|entry| entry.lapse.as_ref()) {
        return match lapse.reason {
            LapseReason::SessionEnded => InstanceStatus::PersonSessionExpired,
            reason => InstanceStatus::SessionLapsed { reason },
        };
    }
    if account.status == AccountStatus::SignedOut {
        return InstanceStatus::SignedOut;
    }
    if seen.person(&account.id) == PersonSession::Ended {
        return InstanceStatus::PersonSessionExpired;
    }
    match seen.health.get(&account.id) {
        Some(InstanceHealth::BelowFloor(gap)) => InstanceStatus::VersionTooOld(gap.clone()),
        Some(InstanceHealth::Unreachable { since }) => {
            InstanceStatus::Unreachable { since: *since }
        },
        Some(InstanceHealth::Reachable) | None => InstanceStatus::SignedIn,
    }
}
