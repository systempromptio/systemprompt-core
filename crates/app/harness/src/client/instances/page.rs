//! The Instances page: every known instance in the person's order, its
//! name, its status and the actions its row offers, and the removal waiting
//! for confirmation.
//!
//! A name the person gave wins over the instance's label; a name another
//! instance also shows gets its host beside it. Removing asks first: the
//! confirmation names the instance, whether it is the active one and which
//! signed-in instance the account store makes active in its place.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::accounts::AccountsSnapshot;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{AccountStatus, AccountView};
pub use systemprompt_screens::governance::InstanceName;

use super::ledger::InstanceLedger;
use super::status::{InstanceObservations, InstanceStatus, instance_status};
use crate::client::screen::governance::host;

/// An action an instance's row offers on the Instances page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceRowAction {
    SignIn,
    SignInAgain,
    MakeActive,
    Rename,
    MoveUp,
    MoveDown,
    SignOut,
    Remove,
}

/// One instance's row on the Instances page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceRow {
    pub id: AccountId,
    pub name: InstanceName,
    pub custom_name: bool,
    pub host: String,
    pub url: String,
    pub user: Option<String>,
    pub organisation: Option<String>,
    pub active: bool,
    pub status: InstanceStatus,
    pub actions: Vec<InstanceRowAction>,
}

/// A removal waiting for the person's confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveConfirm {
    pub account: AccountId,
    pub name: InstanceName,
    pub active: bool,
    pub signed_in: bool,
    pub successor: Option<AccountId>,
}

/// The Instances page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstancesPage {
    pub rows: Vec<InstanceRow>,
    pub confirm: Option<RemoveConfirm>,
    pub signing_in: Option<String>,
}

/// What the Instances page is derived from.
#[derive(Debug, Clone, Copy)]
pub struct PageInputs<'a> {
    pub accounts: &'a AccountsSnapshot,
    pub ledger: &'a InstanceLedger,
    pub seen: &'a InstanceObservations,
    pub confirming: Option<&'a AccountId>,
}

#[must_use]
pub fn instances_page(inputs: PageInputs<'_>) -> InstancesPage {
    let ordered = inputs.ledger.ordered(&inputs.accounts.accounts);
    let last = ordered.len().saturating_sub(1);
    let rows: Vec<InstanceRow> = ordered
        .iter()
        .enumerate()
        .map(|(index, account)| row(account, index, last, inputs))
        .collect();
    let confirm = inputs
        .confirming
        .and_then(|id| rows.iter().find(|row| &row.id == id))
        .map(|row| RemoveConfirm {
            account: row.id.clone(),
            name: row.name.clone(),
            active: row.active,
            signed_in: row.status.holds_credential(),
            successor: successor(&inputs.accounts.accounts, &row.id, row.active),
        });
    InstancesPage {
        rows,
        confirm,
        signing_in: inputs.accounts.signing_in.clone(),
    }
}

fn row(account: &AccountView, index: usize, last: usize, inputs: PageInputs<'_>) -> InstanceRow {
    let entry = inputs.ledger.entry(&account.id);
    let status = instance_status(account, entry, inputs.seen);
    InstanceRow {
        id: account.id.clone(),
        name: instance_name(account, inputs.ledger, &inputs.accounts.accounts),
        custom_name: entry.is_some_and(|entry| entry.name.is_some()),
        host: host(&account.url),
        url: account.url.clone(),
        user: account.user.clone().filter(|user| !user.trim().is_empty()),
        organisation: account.org.clone().filter(|org| !org.trim().is_empty()),
        active: account.active,
        actions: actions(account.active, &status, index, last),
        status,
    }
}

fn actions(
    active: bool,
    status: &InstanceStatus,
    index: usize,
    last: usize,
) -> Vec<InstanceRowAction> {
    let mut actions = Vec::new();
    match status {
        InstanceStatus::SignedOut => actions.push(InstanceRowAction::SignIn),
        InstanceStatus::SessionLapsed { .. } | InstanceStatus::PersonSessionExpired => {
            actions.push(InstanceRowAction::SignInAgain);
        },
        InstanceStatus::SignedIn | InstanceStatus::Unreachable { .. } if !active => {
            actions.push(InstanceRowAction::MakeActive);
        },
        InstanceStatus::SignedIn
        | InstanceStatus::Unreachable { .. }
        | InstanceStatus::VersionTooOld(_) => {},
    }
    actions.push(InstanceRowAction::Rename);
    if index > 0 {
        actions.push(InstanceRowAction::MoveUp);
    }
    if index < last {
        actions.push(InstanceRowAction::MoveDown);
    }
    if *status != InstanceStatus::SignedOut {
        actions.push(InstanceRowAction::SignOut);
    }
    actions.push(InstanceRowAction::Remove);
    actions
}

#[must_use]
pub fn instance_name(
    account: &AccountView,
    ledger: &InstanceLedger,
    all: &[AccountView],
) -> InstanceName {
    let shown = shown_label(account, ledger);
    if shown.is_empty() {
        return InstanceName::Host(host(&account.url));
    }
    let collides = all.iter().any(|other| {
        other.id != account.id && shown_label(other, ledger).eq_ignore_ascii_case(&shown)
    });
    if collides {
        InstanceName::LabelAndHost {
            label: shown,
            host: host(&account.url),
        }
    } else {
        InstanceName::Label(shown)
    }
}

fn shown_label(account: &AccountView, ledger: &InstanceLedger) -> String {
    ledger
        .entry(&account.id)
        .and_then(|entry| entry.name.as_deref())
        .unwrap_or(&account.label)
        .trim()
        .to_owned()
}

// Why: the account store makes the first other signed-in account active, in
// its own order, when the active one leaves; the confirmation names that one.
fn successor(accounts: &[AccountView], leaving: &AccountId, active: bool) -> Option<AccountId> {
    if !active {
        return None;
    }
    accounts
        .iter()
        .find(|account| &account.id != leaving && account.status == AccountStatus::SignedIn)
        .map(|account| account.id.clone())
}
