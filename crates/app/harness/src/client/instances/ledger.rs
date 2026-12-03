//! The instance ledger: this install's own arrangement of its instances.
//!
//! The account store (`systemprompt_device::accounts`) holds the instances,
//! their credentials and the active one. The ledger holds what the person
//! arranges beside it: the order the Instances page lists them in, a name of
//! their own, the lapse that waits for a new sign-in, and each instance's
//! project order. `reconcile` follows the account store: an instance it no
//! longer knows leaves, a new one is appended, and a lapse other than an
//! ended person session ends once the account is signed in again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{AccountStatus, AccountView};
use systemprompt_identifiers::engine::ProjectId;

pub const LEDGER_VERSION: u32 = 1;
pub const NAME_LIMIT: usize = 64;

/// Why an instance waits for the person to sign in again.
///
/// `expired` and `revoked` are the instance refusing the device credential
/// (it answers both alike today, so core records `revoked`), `refused` a
/// session token minted fresh from a credential it still takes, and
/// `session-ended` the person's own session ending while the credential
/// stays kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LapseReason {
    Expired,
    Revoked,
    Refused,
    SessionEnded,
}

/// A recorded lapse: why, when, whether the credential was kept in the store
/// and whether the instance was the active one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapseRecord {
    pub reason: LapseReason,
    pub at: DateTime<Utc>,
    pub kept: bool,
    pub was_active: bool,
}

/// One known instance as this install arranges it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceEntry {
    pub account: AccountId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lapse: Option<LapseRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<ProjectId>,
}

impl InstanceEntry {
    #[must_use]
    pub const fn new(account: AccountId) -> Self {
        Self {
            account,
            name: None,
            lapse: None,
            projects: Vec::new(),
        }
    }
}

/// The instances' order, names, lapses and project orders of one install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceLedger {
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<InstanceEntry>,
}

impl Default for InstanceLedger {
    fn default() -> Self {
        Self {
            version: LEDGER_VERSION,
            entries: Vec::new(),
        }
    }
}

/// Why a name was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RenameError {
    #[error("no instance {account} is known")]
    Unknown { account: AccountId },
    #[error("a name is at most {limit} characters")]
    TooLong { limit: usize },
    #[error("a name holds no control character")]
    ControlCharacter,
}

/// One place up or down a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListStep {
    Up,
    Down,
}

impl InstanceLedger {
    #[must_use]
    pub fn entry(&self, account: &AccountId) -> Option<&InstanceEntry> {
        self.entries.iter().find(|entry| &entry.account == account)
    }

    pub(crate) fn entry_mut(&mut self, account: &AccountId) -> &mut InstanceEntry {
        let index = self.position(account).unwrap_or_else(|| {
            self.entries.push(InstanceEntry::new(account.clone()));
            self.entries.len() - 1
        });
        &mut self.entries[index]
    }

    fn position(&self, account: &AccountId) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| &entry.account == account)
    }

    pub fn reconcile(&mut self, accounts: &[AccountView]) {
        self.entries
            .retain(|entry| accounts.iter().any(|account| account.id == entry.account));
        for account in accounts {
            let entry = self.entry_mut(&account.id);
            let resumed = account.status == AccountStatus::SignedIn
                && entry
                    .lapse
                    .as_ref()
                    .is_some_and(|lapse| lapse.reason != LapseReason::SessionEnded);
            if resumed {
                entry.lapse = None;
            }
        }
    }

    #[must_use]
    pub fn ordered<'a>(&self, accounts: &'a [AccountView]) -> Vec<&'a AccountView> {
        let mut ordered: Vec<&AccountView> = self
            .entries
            .iter()
            .filter_map(|entry| accounts.iter().find(|account| account.id == entry.account))
            .collect();
        ordered.extend(
            accounts
                .iter()
                .filter(|account| self.position(&account.id).is_none()),
        );
        ordered
    }

    pub fn rename(&mut self, account: &AccountId, typed: &str) -> Result<bool, RenameError> {
        if self.position(account).is_none() {
            return Err(RenameError::Unknown {
                account: account.clone(),
            });
        }
        let name = typed.trim();
        if name.chars().count() > NAME_LIMIT {
            return Err(RenameError::TooLong { limit: NAME_LIMIT });
        }
        if name.chars().any(char::is_control) {
            return Err(RenameError::ControlCharacter);
        }
        let next = (!name.is_empty()).then(|| name.to_owned());
        let entry = self.entry_mut(account);
        let changed = entry.name != next;
        entry.name = next;
        Ok(changed)
    }

    pub fn move_to(&mut self, account: &AccountId, index: usize) -> bool {
        let Some(from) = self.position(account) else {
            return false;
        };
        let to = index.min(self.entries.len() - 1);
        if from == to {
            return false;
        }
        let entry = self.entries.remove(from);
        self.entries.insert(to, entry);
        true
    }

    pub fn step(&mut self, account: &AccountId, step: ListStep) -> bool {
        let Some(from) = self.position(account) else {
            return false;
        };
        match step {
            ListStep::Up if from > 0 => self.move_to(account, from - 1),
            ListStep::Down if from + 1 < self.entries.len() => self.move_to(account, from + 1),
            ListStep::Up | ListStep::Down => false,
        }
    }

    pub fn forget(&mut self, account: &AccountId) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| &entry.account != account);
        before != self.entries.len()
    }

    pub fn lapse(&mut self, account: &AccountId, record: LapseRecord) {
        self.entry_mut(account).lapse = Some(record);
    }

    pub fn resume(&mut self, account: &AccountId) -> Option<LapseRecord> {
        self.position(account)?;
        self.entry_mut(account).lapse.take()
    }
}
