use chrono::{DateTime, TimeDelta, Utc};
use systemprompt_device::accounts::AccountsSnapshot;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::view::{AccountStatus, AccountView};
use systemprompt_harness::client::instances::{InstanceLedger, LapseReason, LapseRecord};

pub(super) fn at(seconds: i64) -> DateTime<Utc> {
    DateTime::<Utc>::UNIX_EPOCH + TimeDelta::seconds(seconds)
}

pub(super) fn id(name: &str) -> AccountId {
    AccountId::new(name)
}

pub(super) fn account(name: &str, label: &str, active: bool, status: AccountStatus) -> AccountView {
    AccountView {
        id: id(name),
        label: label.to_owned(),
        url: format!("https://{name}.example.com"),
        user: Some("ada@example.com".to_owned()),
        org: None,
        status,
        active,
        fingerprint: None,
        pinned: None,
        trusted: true,
    }
}

pub(super) fn snapshot(accounts: Vec<AccountView>) -> AccountsSnapshot {
    let active = accounts
        .iter()
        .find(|account| account.active)
        .map(|account| account.id.clone());
    AccountsSnapshot {
        accounts,
        active,
        secure_storage: true,
        ..AccountsSnapshot::default()
    }
}

pub(super) fn ledger_of(snapshot: &AccountsSnapshot) -> InstanceLedger {
    let mut ledger = InstanceLedger::default();
    ledger.reconcile(&snapshot.accounts);
    ledger
}

pub(super) fn lapse(reason: LapseReason, was_active: bool) -> LapseRecord {
    LapseRecord {
        reason,
        at: at(100),
        kept: true,
        was_active,
    }
}
