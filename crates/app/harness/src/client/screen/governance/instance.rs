//! An instance's row: its name, sync line, holdings, key and actions.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_device::accounts::AccountsSnapshot;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{
    AccountStatus, AccountView, KeyFingerprint, SyncCounts, SyncStatus,
};

use super::{InstanceAction, KeyTrust, LastSynced, SyncLine, ago};

const FINGERPRINT_HEAD: usize = 16;

/// How an instance is named: its label, or its host when it has none, or
/// both when another instance has the same label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceName {
    Label(String),
    Host(String),
    LabelAndHost { label: String, host: String },
}

/// One instance's row on the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstanceModel {
    pub id: AccountId,
    pub name: InstanceName,
    pub url: String,
    pub user: Option<String>,
    pub organisation: Option<String>,
    pub active: bool,
    pub signed_in: bool,
    pub sync: SyncLine,
    pub holds: Option<SyncCounts>,
    pub fingerprint: Option<String>,
    pub key: Option<KeyTrust>,
    pub actions: Vec<InstanceAction>,
}

/// What the page is derived from.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    pub accounts: &'a AccountsSnapshot,
    pub sync: Option<&'a SyncStatus>,
    pub last_synced: Option<&'a LastSynced>,
    pub now: DateTime<Utc>,
}

#[must_use]
pub fn instances(inputs: Inputs<'_>) -> Vec<InstanceModel> {
    inputs
        .accounts
        .accounts
        .iter()
        .map(|account| instance(account, inputs))
        .collect()
}

fn instance(account: &AccountView, inputs: Inputs<'_>) -> InstanceModel {
    let signed_in = account.status == AccountStatus::SignedIn;
    let key = inputs
        .accounts
        .offers
        .iter()
        .find(|pending| pending.account == account.id)
        .map(|pending| KeyTrust {
            offered: pending.offer.offered.clone(),
            pinned: pending.offer.pinned.clone(),
        });
    let sync = sync_line(account, signed_in, inputs);
    InstanceModel {
        id: account.id.clone(),
        name: display_name(account, &inputs.accounts.accounts),
        url: account.url.clone(),
        user: account.user.clone().filter(|user| !user.trim().is_empty()),
        organisation: account.org.clone().filter(|org| !org.trim().is_empty()),
        active: account.active,
        signed_in,
        sync,
        holds: holds(account, inputs),
        fingerprint: account.pinned.as_ref().map(short_fingerprint),
        actions: actions(account, signed_in, key.is_some(), inputs.sync.is_some()),
        key,
    }
}

fn sync_line(account: &AccountView, signed_in: bool, inputs: Inputs<'_>) -> SyncLine {
    if !signed_in {
        return SyncLine::SignedOut;
    }
    if !account.active {
        return SyncLine::Inactive;
    }
    let Some(status) = inputs.sync else {
        return SyncLine::NoSync;
    };
    if status.account() != Some(&account.id) {
        return SyncLine::Waiting;
    }
    match status {
        SyncStatus::Idle => SyncLine::Waiting,
        SyncStatus::Syncing { .. } => SyncLine::Syncing,
        SyncStatus::Synced { at, .. } => SyncLine::Synced {
            ago: ago(*at, inputs.now),
        },
        SyncStatus::Error { kind, at, .. } => SyncLine::Failed {
            kind: *kind,
            ago: ago(*at, inputs.now),
        },
    }
}

fn holds(account: &AccountView, inputs: Inputs<'_>) -> Option<SyncCounts> {
    if !account.active || account.status != AccountStatus::SignedIn {
        return None;
    }
    if let Some(SyncStatus::Synced {
        account: synced,
        counts,
        ..
    }) = inputs.sync
        && synced == &account.id
    {
        return Some(counts.clone());
    }
    inputs
        .last_synced
        .filter(|last| last.account == account.id)
        .map(|last| last.counts.clone())
}

fn actions(
    account: &AccountView,
    signed_in: bool,
    key_pending: bool,
    sync_running: bool,
) -> Vec<InstanceAction> {
    let mut actions = Vec::new();
    if !signed_in {
        actions.extend([InstanceAction::SignIn, InstanceAction::Remove]);
        return actions;
    }
    if key_pending {
        actions.push(InstanceAction::Trust);
    }
    if !account.active {
        actions.push(InstanceAction::MakeActive);
    } else if sync_running && !key_pending {
        actions.push(InstanceAction::SyncNow);
    }
    actions.extend([InstanceAction::SignOut, InstanceAction::Remove]);
    actions
}

#[must_use]
pub fn display_name(account: &AccountView, all: &[AccountView]) -> InstanceName {
    let label = account.label.trim();
    if label.is_empty() {
        return InstanceName::Host(host(&account.url));
    }
    let collides = all
        .iter()
        .any(|other| other.id != account.id && other.label.trim().eq_ignore_ascii_case(label));
    if collides {
        InstanceName::LabelAndHost {
            label: label.to_owned(),
            host: host(&account.url),
        }
    } else {
        InstanceName::Label(label.to_owned())
    }
}

#[must_use]
pub fn host(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_owned))
        .unwrap_or_else(|| url.to_owned())
}

#[must_use]
pub fn short_fingerprint(fingerprint: &KeyFingerprint) -> String {
    let full = fingerprint.as_str();
    let (algorithm, hash) = full.split_once(':').unwrap_or(("", full));
    if hash.chars().count() <= FINGERPRINT_HEAD {
        return full.to_owned();
    }
    let head: String = hash.chars().take(FINGERPRINT_HEAD).collect();
    if algorithm.is_empty() {
        format!("{head}…")
    } else {
        format!("{algorithm}:{head}…")
    }
}
