//! The paired desktop kept in sealed secret storage: written, read back
//! whole, forgotten, and a damaged record refused.

use std::sync::Arc;

use systemprompt_harness::client::sign_in::{MemoryStore, SealedStore};
use systemprompt_identifiers::DeviceId;
use systemprompt_mobile::{DesktopVault, KeptDesktop, LinkFault, PAIRING_KEY, SealedDesktopVault};
use systemprompt_remote::keys::KeyPair;

fn kept(device: Option<&str>) -> KeptDesktop {
    KeptDesktop {
        instance: "https://demo.example".to_owned(),
        desktop_key: KeyPair::generate().expect("a key").public,
        phone_key: KeyPair::generate().expect("a key"),
        credential: "sprd1_kept".to_owned(),
        device: device.map(|id| DeviceId::try_new(id).expect("an id")),
    }
}

#[test]
fn a_kept_desktop_reads_back_whole_and_is_forgotten() {
    let store = Arc::new(MemoryStore::default());
    let vault = SealedDesktopVault::new(store.clone());
    assert!(vault.open().expect("opens").is_none());
    for desktop in [kept(Some("device-7")), kept(None)] {
        vault.keep(&desktop).expect("keeps");
        assert_eq!(vault.open().expect("opens"), Some(desktop));
    }
    let reopened = SealedDesktopVault::new(store.clone());
    assert!(reopened.open().expect("opens").is_some());
    vault.forget().expect("forgets");
    assert!(reopened.open().expect("opens").is_none());
}

#[test]
fn a_damaged_record_is_a_vault_fault() {
    let store = Arc::new(MemoryStore::default());
    let vault = SealedDesktopVault::new(store.clone());
    vault.keep(&kept(Some("device-7"))).expect("keeps");
    let mut bytes = store.get(PAIRING_KEY).expect("reads").expect("kept");
    bytes.truncate(bytes.len() - 3);
    store.put(PAIRING_KEY, bytes).expect("writes");
    assert_eq!(vault.open(), Err(LinkFault::Vault));
    store.put(PAIRING_KEY, b"nope".to_vec()).expect("writes");
    assert_eq!(vault.open(), Err(LinkFault::Vault));
}
