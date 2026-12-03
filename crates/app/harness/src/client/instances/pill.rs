//! The instance pill: the active instance and, by icon, tone and a few
//! words, how it stands; and the signed-in instances its menu switches to.
//!
//! An active instance whose sign-in lapsed keeps the pill, which leads back
//! to signing in. The order of the checks is `DynWork`'s: a lapse, the person's
//! session ending within a day, the version floor, an unreachable instance, a
//! failed sync, a key waiting for trust, then the sync under way, done or
//! waiting.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_device::accounts::AccountsSnapshot;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{AccountStatus, AccountView, SyncStatus};

use super::ledger::InstanceLedger;
use super::page::{InstanceName, instance_name};
use super::status::{InstanceObservations, InstanceStatus, instance_status};

/// The pill's icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillIcon {
    Alert,
    Refresh,
    Check,
    Server,
}

/// The pill's tone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Neutral,
    Success,
    Warning,
    Danger,
}

/// The few words the pill shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillWord {
    SignIn,
    Expiring,
    Update,
    Offline,
    Error,
    Key,
    Syncing,
    Connected,
    Waiting,
}

/// The instance pill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstancePill {
    pub account: AccountId,
    pub name: InstanceName,
    pub status: InstanceStatus,
    pub icon: PillIcon,
    pub tone: PillTone,
    pub word: PillWord,
    pub ends: Option<DateTime<Utc>>,
}

/// An instance the pill's menu offers to switch to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PillSwitch {
    pub account: AccountId,
    pub name: InstanceName,
}

/// What the pill is derived from.
#[derive(Debug, Clone, Copy)]
pub struct PillInputs<'a> {
    pub accounts: &'a AccountsSnapshot,
    pub ledger: &'a InstanceLedger,
    pub seen: &'a InstanceObservations,
    pub sync: Option<&'a SyncStatus>,
    pub now: DateTime<Utc>,
}

#[must_use]
pub fn pill_account<'a>(
    accounts: &'a AccountsSnapshot,
    ledger: &InstanceLedger,
) -> Option<&'a AccountView> {
    let all = &accounts.accounts;
    all.iter().find(|account| account.active).or_else(|| {
        all.iter().find(|account| {
            ledger
                .entry(&account.id)
                .and_then(|entry| entry.lapse.as_ref())
                .is_some_and(|lapse| lapse.was_active)
        })
    })
}

#[must_use]
pub fn instance_pill(inputs: PillInputs<'_>) -> Option<InstancePill> {
    let account = pill_account(inputs.accounts, inputs.ledger)?;
    let status = instance_status(account, inputs.ledger.entry(&account.id), inputs.seen);
    let person = inputs.seen.person(&account.id);
    let ends = person
        .ends_soon(inputs.now)
        .then(|| person.until())
        .flatten();
    let (icon, tone, word) = if ends.is_some() && !status.needs_sign_in() {
        (PillIcon::Alert, PillTone::Warning, PillWord::Expiring)
    } else {
        look(account, &status, inputs)
    };
    Some(InstancePill {
        account: account.id.clone(),
        name: instance_name(account, inputs.ledger, &inputs.accounts.accounts),
        status,
        icon,
        tone,
        word,
        ends,
    })
}

fn look(
    account: &AccountView,
    status: &InstanceStatus,
    inputs: PillInputs<'_>,
) -> (PillIcon, PillTone, PillWord) {
    let key_pending = inputs
        .accounts
        .offers
        .iter()
        .any(|offer| offer.account == account.id);
    let sync = inputs
        .sync
        .filter(|sync| sync.account() == Some(&account.id));
    match (status, sync) {
        (
            InstanceStatus::SessionLapsed { .. }
            | InstanceStatus::PersonSessionExpired
            | InstanceStatus::SignedOut,
            _,
        ) => (PillIcon::Alert, PillTone::Warning, PillWord::SignIn),
        (InstanceStatus::VersionTooOld(_), _) => {
            (PillIcon::Alert, PillTone::Warning, PillWord::Update)
        },
        (InstanceStatus::Unreachable { .. }, _) => {
            (PillIcon::Alert, PillTone::Danger, PillWord::Offline)
        },
        (_, Some(SyncStatus::Error { .. })) => (PillIcon::Alert, PillTone::Danger, PillWord::Error),
        _ if key_pending => (PillIcon::Alert, PillTone::Warning, PillWord::Key),
        (_, Some(SyncStatus::Syncing { .. })) => {
            (PillIcon::Refresh, PillTone::Neutral, PillWord::Syncing)
        },
        (_, Some(SyncStatus::Synced { .. })) => {
            (PillIcon::Check, PillTone::Success, PillWord::Connected)
        },
        _ => (PillIcon::Server, PillTone::Neutral, PillWord::Waiting),
    }
}

#[must_use]
pub fn pill_switches(accounts: &AccountsSnapshot, ledger: &InstanceLedger) -> Vec<PillSwitch> {
    ledger
        .ordered(&accounts.accounts)
        .into_iter()
        .filter(|account| !account.active && account.status == AccountStatus::SignedIn)
        .filter(|account| {
            ledger
                .entry(&account.id)
                .is_none_or(|entry| entry.lapse.is_none())
        })
        .map(|account| PillSwitch {
            account: account.id.clone(),
            name: instance_name(account, ledger, &accounts.accounts),
        })
        .collect()
}
