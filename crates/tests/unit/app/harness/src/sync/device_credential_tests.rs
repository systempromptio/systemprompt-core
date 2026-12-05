//! The account's device credential: read from the store at each call, so a
//! re-enrolment is used by the next call; a refused credential is renewed by
//! one enrolment, however many callers saw the refusal at once; a device
//! enrolled for another user is not the account's. Every renewal of one
//! store, and of each of its clones, goes through the store's one gate.

use systemprompt_device::accounts::DeviceEntry;
use systemprompt_device::control::{DeviceCredentialSource, Renewal};
use systemprompt_device::protocol::DeviceCredential;
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_harness::sync::device_credential::{
    AccountDevice, DeviceRenewal, EnrolScope, device_for,
};
use systemprompt_harness::sync::ports::Store;
use systemprompt_identifiers::{DeviceId, UserId};

use crate::sync::fake_ports::FakeStore;

const OLD: &str = "sp_device_old";

fn entry(user: &str, credential: &str) -> DeviceEntry {
    DeviceEntry {
        device_id: DeviceId::try_new("device-1").unwrap(),
        user: UserId::new(user),
        installation: Some("installation-1".to_owned()),
        credential: DeviceCredential::new(credential).unwrap(),
    }
}

fn held(store: &FakeStore) -> AccountDevice<FakeStore> {
    AccountDevice {
        store: store.clone(),
        instance: store.instance.clone(),
        account: AccountId::new("a-1"),
        user: UserId::new("u-1"),
        label: "Harness on WS-01".to_owned(),
    }
}

fn enrolled(store: &FakeStore) -> FakeStore {
    store.state().device = Some(entry("u-1", OLD));
    store.clone()
}

async fn current(device: &AccountDevice<FakeStore>) -> String {
    device
        .current()
        .await
        .expect("a device is held")
        .expose()
        .to_owned()
}

#[tokio::test]
async fn the_next_call_after_a_re_enrolment_uses_the_new_credential() {
    let store = enrolled(&FakeStore::default());
    let device = held(&store);
    assert_eq!(current(&device).await, OLD);

    store.state().device = Some(entry("u-1", "sp_device_new"));

    assert_eq!(current(&device).await, "sp_device_new");
}

#[tokio::test]
async fn a_refused_credential_is_renewed_by_one_enrolment() {
    let store = enrolled(&FakeStore::default());
    let device = held(&store);
    let refused = DeviceCredential::new(OLD).unwrap();

    assert_eq!(device.renew(Some(&refused)).await, Renewal::Renewed);

    assert_eq!(store.instance.state().enrolments, 1);
    assert_eq!(store.state().forgotten, 1);
    assert_eq!(current(&device).await, "sp_device_1");
}

#[tokio::test]
async fn refusals_seen_at_once_by_control_and_sync_enrol_once() {
    let store = enrolled(&FakeStore::default());
    let renewal = DeviceRenewal::of(&store);
    let control = held(&store);
    let refused = DeviceCredential::new(OLD).unwrap();
    let account = AccountId::new("a-1");
    let user = UserId::new("u-1");
    let sync = async {
        renewal
            .forget_refused(&store, &account, &refused)
            .await
            .unwrap();
        renewal
            .enrol(EnrolScope {
                store: &store,
                instance: &store.instance,
                account: &account,
                user: &user,
                label: "Harness on WS-01",
            })
            .await
            .unwrap()
    };

    let (renewed, kept) = tokio::join!(control.renew(Some(&refused)), sync);

    assert_eq!(renewed, Renewal::Renewed);
    assert_eq!(store.instance.state().enrolments, 1, "one enrolment");
    assert_eq!(store.state().forgotten, 1, "one forget");
    assert_eq!(kept.credential.expose(), "sp_device_1");
    assert_eq!(current(&control).await, "sp_device_1");
}

#[tokio::test]
async fn a_refused_enrolment_reads_as_refused() {
    let store = enrolled(&FakeStore::default());
    store.instance.state().enrol_fails = true;
    let device = held(&store);
    let refused = DeviceCredential::new(OLD).unwrap();

    assert_eq!(device.renew(Some(&refused)).await, Renewal::Refused);
    assert!(device.current().await.is_none());
}

#[tokio::test]
async fn a_device_of_another_user_is_not_the_accounts() {
    let store = FakeStore::default();
    store.state().device = Some(entry("u-2", OLD));
    let account = AccountId::new("a-1");

    assert!(
        device_for(&store, &account, &UserId::new("u-1"))
            .unwrap()
            .is_none()
    );
    assert!(held(&store).current().await.is_none());
    assert!(
        device_for(&store, &account, &UserId::new("u-2"))
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn every_renewal_of_a_store_and_its_clones_shares_one_gate() {
    let store = FakeStore::default();
    let clone = store.clone();
    let gate = store.renewal_gate();
    let held = gate.lock().await;
    assert!(
        clone.renewal_gate().try_lock().is_err(),
        "a clone's renewal waits on the same gate"
    );
    drop(held);
    assert!(clone.renewal_gate().try_lock().is_ok());
}
