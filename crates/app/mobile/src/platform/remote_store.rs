//! The phone platforms' secret storage for the paired desktop, as a
//! [`SealedStore`]: Android's sealed-file store, iOS's Keychain, and on a host
//! build this process's memory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_harness::client::sign_in::SealedStore;

use crate::app::App;

#[cfg(target_os = "android")]
pub(crate) fn pairing_store(app: &App) -> Arc<dyn SealedStore> {
    use systemprompt_device::platform::android::SealedFileStore;
    Arc::new(android::FileSlot::new(SealedFileStore::new(
        app.device().dirs().clone(),
        app.device().sealer(),
    )))
}

// Why: the Keychain's type is private to the platform module, so its three
// calls are captured instead of named.
#[cfg(target_os = "ios")]
pub(crate) fn pairing_store(app: &App) -> Arc<dyn SealedStore> {
    use systemprompt_harness::client::sign_in::VaultError;
    let keychain = app.device().keychain().clone();
    let (reader, remover) = (keychain.clone(), keychain.clone());
    Arc::new(ios::CallSlot {
        put: Box::new(move |key, bytes| {
            keychain
                .write(key, bytes)
                .map_err(|_refused| VaultError::Write)
        }),
        get: Box::new(move |key| {
            reader
                .read(key)
                .map(|kept| kept.map(|bytes| bytes.to_vec()))
                .map_err(|_refused| VaultError::Unreadable)
        }),
        remove: Box::new(move |key| remover.remove(key).map_err(|_refused| VaultError::Write)),
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn pairing_store(_app: &App) -> Arc<dyn SealedStore> {
    Arc::new(systemprompt_harness::client::sign_in::MemoryStore::default())
}

#[cfg(target_os = "android")]
mod android {
    use systemprompt_device::platform::android::SealedFileStore;
    use systemprompt_device::secure::SecureError;
    use systemprompt_harness::client::sign_in::{SealedStore, VaultError};

    const SERVICE: &str = "systemprompt-mobile-remote";

    #[derive(Debug)]
    pub(super) struct FileSlot {
        store: SealedFileStore,
    }

    impl FileSlot {
        pub(super) const fn new(store: SealedFileStore) -> Self {
            Self { store }
        }
    }

    fn failed(error: &SecureError, otherwise: VaultError) -> VaultError {
        match error {
            SecureError::Unavailable { .. } | SecureError::Unsupported => VaultError::Unavailable,
            other => {
                tracing::warn!(error = %other, "the paired desktop's sealed file failed");
                otherwise
            },
        }
    }

    impl SealedStore for FileSlot {
        fn put(&self, key: &str, sealed: Vec<u8>) -> Result<(), VaultError> {
            self.store
                .store(SERVICE, key, &sealed)
                .map_err(|error| failed(&error, VaultError::Write))
        }

        fn get(&self, key: &str) -> Result<Option<Vec<u8>>, VaultError> {
            self.store
                .load(SERVICE, key)
                .map(|kept| kept.map(|bytes| bytes.to_vec()))
                .map_err(|error| failed(&error, VaultError::Unreadable))
        }

        fn remove(&self, key: &str) -> Result<(), VaultError> {
            self.store
                .delete(SERVICE, key)
                .map_err(|error| failed(&error, VaultError::Write))
        }
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use std::fmt;

    use systemprompt_harness::client::sign_in::{SealedStore, VaultError};

    type Put = Box<dyn Fn(&str, &[u8]) -> Result<(), VaultError> + Send + Sync>;
    type Get = Box<dyn Fn(&str) -> Result<Option<Vec<u8>>, VaultError> + Send + Sync>;
    type Remove = Box<dyn Fn(&str) -> Result<(), VaultError> + Send + Sync>;

    pub(super) struct CallSlot {
        pub(super) put: Put,
        pub(super) get: Get,
        pub(super) remove: Remove,
    }

    impl fmt::Debug for CallSlot {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("CallSlot").finish_non_exhaustive()
        }
    }

    impl SealedStore for CallSlot {
        fn put(&self, key: &str, sealed: Vec<u8>) -> Result<(), VaultError> {
            (self.put)(key, &sealed)
        }

        fn get(&self, key: &str) -> Result<Option<Vec<u8>>, VaultError> {
            (self.get)(key)
        }

        fn remove(&self, key: &str) -> Result<(), VaultError> {
            (self.remove)(key)
        }
    }
}
