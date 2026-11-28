//! What sign-in needs from each phone platform's device slice: the vault the
//! sealed credential is kept in and the device fingerprint the instance
//! records.
//!
//! On Android the credential is sealed under the Keystore key and kept as an
//! owner-only file in the container's no-backup directory. iOS has no device
//! platform module yet, so it has no vault and sign-in there is
//! `MobileError::SecureStorageUnavailable`. A host build (tests, a developer
//! run) keeps the credential sealed in this process's memory only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(target_os = "android")]
mod android {
    use std::sync::Arc;

    use systemprompt_device::platform::android::SealedFileStore;
    use systemprompt_device::protocol::Pat;
    use systemprompt_device::secure::SecureError;
    use systemprompt_harness::client::sign_in::{CredentialVault, VaultError};

    use crate::platform::DeviceSlice;

    const SERVICE: &str = "systemprompt-mobile-session";

    #[derive(Debug)]
    struct FileVault {
        store: SealedFileStore,
    }

    impl CredentialVault for FileVault {
        fn keep(&self, instance: &str, pat: &Pat) -> Result<(), VaultError> {
            self.store
                .store(SERVICE, instance, pat.expose().as_bytes())
                .map_err(written)
        }

        fn open(&self, instance: &str) -> Result<Option<Pat>, VaultError> {
            let Some(plain) = self.store.load(SERVICE, instance).map_err(opened)? else {
                return Ok(None);
            };
            let text = std::str::from_utf8(&plain).map_err(|_not_text| VaultError::Unreadable)?;
            Pat::new(text)
                .map(Some)
                .map_err(|_not_a_pat| VaultError::Unreadable)
        }

        fn forget(&self, instance: &str) -> Result<(), VaultError> {
            self.store.delete(SERVICE, instance).map_err(written)
        }
    }

    fn written(error: SecureError) -> VaultError {
        match error {
            SecureError::Unavailable { .. } | SecureError::Unsupported => VaultError::Unavailable,
            other => {
                tracing::warn!(error = %other, "the sealed credential could not be written");
                VaultError::Write
            },
        }
    }

    fn opened(error: SecureError) -> VaultError {
        match error {
            SecureError::Unavailable { .. } | SecureError::Unsupported => VaultError::Unavailable,
            other => {
                tracing::warn!(error = %other, "the sealed credential could not be opened");
                VaultError::Unreadable
            },
        }
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; iOS has no vault"
    )]
    pub(crate) fn credential_vault(device: &DeviceSlice) -> Option<Arc<dyn CredentialVault>> {
        Some(Arc::new(FileVault {
            store: SealedFileStore::new(device.dirs().clone(), device.sealer()),
        }))
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; the other platforms record no fingerprint"
    )]
    pub(crate) fn device_fingerprint(device: &DeviceSlice) -> Option<String> {
        Some(device.install_id().as_str().to_owned())
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use std::sync::Arc;

    use systemprompt_harness::client::sign_in::CredentialVault;

    use crate::platform::DeviceSlice;

    pub(crate) const fn credential_vault(
        _device: &DeviceSlice,
    ) -> Option<Arc<dyn CredentialVault>> {
        None
    }

    pub(crate) const fn device_fingerprint(_device: &DeviceSlice) -> Option<String> {
        None
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod host {
    use std::sync::Arc;

    use systemprompt_device::secure::MemorySealer;
    use systemprompt_harness::client::sign_in::{CredentialVault, MemoryStore, SealedVault};

    use crate::platform::DeviceSlice;

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; iOS has no vault"
    )]
    pub(crate) fn credential_vault(_device: &DeviceSlice) -> Option<Arc<dyn CredentialVault>> {
        Some(Arc::new(SealedVault::new(
            Arc::new(MemorySealer::for_tests()),
            Arc::new(MemoryStore::default()),
        )))
    }

    pub(crate) const fn device_fingerprint(_device: &DeviceSlice) -> Option<String> {
        None
    }
}

#[cfg(target_os = "android")]
pub(crate) use android::{credential_vault, device_fingerprint};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) use host::{credential_vault, device_fingerprint};
#[cfg(target_os = "ios")]
pub(crate) use ios::{credential_vault, device_fingerprint};
