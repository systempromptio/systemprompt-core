use std::sync::Arc;

use systemprompt_device::view::AccountStatus;
use systemprompt_harness::client::instances::{
    AddressProblem, FileLedgerStore, InstanceBook, InstanceLedger, InstanceUrl, LapseReason,
    LedgerStore, ListStep, MemoryLedgerStore, NAME_LIMIT, RenameError, ThisDevice, computer_label,
    device_name,
};
use systemprompt_models::devices::DevicePlatform;

use super::support::{account, id, lapse, ledger_of, snapshot};

fn three() -> InstanceLedger {
    ledger_of(&snapshot(vec![
        account("a", "A", true, AccountStatus::SignedIn),
        account("b", "B", false, AccountStatus::SignedIn),
        account("c", "C", false, AccountStatus::SignedOut),
    ]))
}

fn order(ledger: &InstanceLedger) -> Vec<String> {
    ledger
        .entries
        .iter()
        .map(|entry| entry.account.as_str().to_owned())
        .collect()
}

#[test]
fn an_address_without_a_scheme_is_https_and_a_loopback_one_is_http() {
    let typed = InstanceUrl::parse(" governance.example.com/ ").map(|url| url.to_string());
    assert_eq!(typed, Ok("https://governance.example.com".to_owned()));
    let loopback = InstanceUrl::parse("127.0.0.1:18101").map(|url| url.to_string());
    assert_eq!(loopback, Ok("http://127.0.0.1:18101".to_owned()));
    let local = InstanceUrl::parse("localhost:4096").map(|url| url.host());
    assert_eq!(local, Ok("localhost:4096".to_owned()));
}

#[test]
fn an_address_that_names_no_instance_is_refused() {
    assert_eq!(InstanceUrl::parse("   "), Err(AddressProblem::Empty));
    assert_eq!(
        InstanceUrl::parse("ftp://example.com"),
        Err(AddressProblem::Format)
    );
    assert_eq!(InstanceUrl::parse("https://"), Err(AddressProblem::Format));
    assert!(InstanceUrl::parse("example.com/").is_ok_and(|url| url.names("https://example.com")));
}

#[test]
fn reconcile_appends_new_instances_and_drops_gone_ones() {
    let mut ledger = three();
    assert!(ledger.step(&id("c"), ListStep::Up));
    ledger.reconcile(&[
        account("c", "C", false, AccountStatus::SignedOut),
        account("a", "A", true, AccountStatus::SignedIn),
        account("d", "D", false, AccountStatus::SignedIn),
    ]);
    assert_eq!(order(&ledger), ["a", "c", "d"]);
}

#[test]
fn a_lapse_ends_with_a_new_sign_in_but_an_ended_person_session_waits() {
    let mut ledger = three();
    ledger.lapse(&id("a"), lapse(LapseReason::Revoked, true));
    ledger.lapse(&id("b"), lapse(LapseReason::SessionEnded, false));
    ledger.reconcile(&[
        account("a", "A", true, AccountStatus::SignedIn),
        account("b", "B", false, AccountStatus::SignedIn),
    ]);
    assert!(
        ledger
            .entry(&id("a"))
            .is_some_and(|entry| entry.lapse.is_none())
    );
    assert!(
        ledger
            .entry(&id("b"))
            .is_some_and(|entry| entry.lapse.is_some())
    );
    assert!(ledger.resume(&id("b")).is_some());
    assert!(ledger.resume(&id("zz")).is_none());
}

#[test]
fn rename_trims_clears_and_refuses() {
    let mut ledger = three();
    assert_eq!(ledger.rename(&id("a"), "  Work  "), Ok(true));
    assert_eq!(ledger.rename(&id("a"), "Work"), Ok(false));
    assert_eq!(
        ledger.entry(&id("a")).and_then(|entry| entry.name.clone()),
        Some("Work".to_owned())
    );
    assert_eq!(ledger.rename(&id("a"), " "), Ok(true));
    assert!(
        ledger
            .entry(&id("a"))
            .is_some_and(|entry| entry.name.is_none())
    );
    let long = "x".repeat(NAME_LIMIT + 1);
    assert_eq!(
        ledger.rename(&id("a"), &long),
        Err(RenameError::TooLong { limit: NAME_LIMIT })
    );
    assert_eq!(
        ledger.rename(&id("a"), "a\tb"),
        Err(RenameError::ControlCharacter)
    );
    assert_eq!(
        ledger.rename(&id("zz"), "x"),
        Err(RenameError::Unknown { account: id("zz") })
    );
}

#[test]
fn moves_and_steps_stop_at_the_ends() {
    let mut ledger = three();
    assert!(!ledger.step(&id("a"), ListStep::Up));
    assert!(!ledger.step(&id("c"), ListStep::Down));
    assert!(ledger.move_to(&id("c"), 0));
    assert_eq!(order(&ledger), ["c", "a", "b"]);
    assert!(ledger.move_to(&id("c"), 99));
    assert_eq!(order(&ledger), ["a", "b", "c"]);
    assert!(!ledger.move_to(&id("zz"), 0));
    assert!(ledger.forget(&id("b")));
    assert!(!ledger.forget(&id("b")));
}

#[test]
fn the_book_saves_only_a_change() {
    let store = Arc::new(MemoryLedgerStore::default());
    let shared: Arc<dyn LedgerStore> = Arc::<MemoryLedgerStore>::clone(&store);
    let book = InstanceBook::open(shared);
    let Ok(book) = book else {
        unreachable!("a memory store opens");
    };
    let unchanged = book.edit(|ledger| ledger.forget(&id("a")));
    assert!(matches!(unchanged, Ok(false)));
    assert!(store.saved().is_none());
    let accounts = [account("a", "A", true, AccountStatus::SignedIn)];
    assert!(book.edit(|ledger| ledger.reconcile(&accounts)).is_ok());
    assert_eq!(store.saved(), Some(book.ledger()));
}

#[test]
fn a_file_store_round_trips_and_refuses_a_newer_version() {
    let dir = tempfile::tempdir().ok();
    let Some(dir) = dir else {
        unreachable!("a temporary directory");
    };
    let store = FileLedgerStore::new(dir.path().join("instances.json"));
    assert!(matches!(store.load(), Ok(None)));
    let mut ledger = three();
    assert_eq!(ledger.rename(&id("b"), "Mine"), Ok(true));
    assert!(store.save(&ledger).is_ok());
    assert!(matches!(store.load(), Ok(Some(read)) if read == ledger));
    ledger.version = 99;
    assert!(store.save(&ledger).is_ok());
    assert!(store.load().is_err());
}

#[test]
fn the_device_is_named_after_the_product_and_the_computer() {
    assert_eq!(computer_label(" studio.local "), "studio");
    assert_eq!(computer_label(".local"), ".local");
    assert_eq!(device_name("Dynwork", "studio.local"), "Dynwork on studio");
    assert_eq!(device_name("Dynwork", " "), "Dynwork");
    assert_eq!(ThisDevice::of(DevicePlatform::Macos), ThisDevice::Mac);
    assert_eq!(ThisDevice::of(DevicePlatform::Windows), ThisDevice::Pc);
    assert_eq!(ThisDevice::of(DevicePlatform::Linux), ThisDevice::Computer);
}
