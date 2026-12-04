use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_device::secure::{Keystore, SecretStore, SecureError, Zeroizing};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug, Default)]
struct MemoryStore(Mutex<BTreeMap<(String, String), Vec<u8>>>);

impl SecretStore for MemoryStore {
    fn name(&self) -> &'static str {
        "memory"
    }

    fn store(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), SecureError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((service.to_owned(), account.to_owned()), secret.to_vec());
        Ok(())
    }

    fn load(
        &self,
        service: &str,
        account: &str,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, SecureError> {
        Ok(self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(service.to_owned(), account.to_owned()))
            .map(|secret| Zeroizing::new(secret.clone())))
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), SecureError> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(service.to_owned(), account.to_owned()));
        Ok(())
    }
}

#[test]
fn memory_store_round_trips_and_deletes() -> TestResult {
    let store = Keystore::new(Arc::new(MemoryStore::default()));
    assert!(store.load("svc", "client")?.is_none());
    store.store("svc", "client", b"secret")?;
    assert_eq!(
        store.load("svc", "client")?.as_deref().map(Vec::as_slice),
        Some(b"secret".as_slice())
    );
    store.delete("svc", "client")?;
    store.delete("svc", "client")?;
    assert!(store.load("svc", "client")?.is_none());
    Ok(())
}
