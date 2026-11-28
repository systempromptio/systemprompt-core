//! What sign-in needs from each phone platform's device slice: the vault the
//! sealed credential is kept in, the file the pinned manifest keys are kept
//! in, and the device fingerprint the instance records.
//!
//! A pinned key is public: it is kept as a plain owner-only file in the app
//! container, one per instance, not in the keystore. On iOS the pins stay in
//! memory until the platform module owns a container directory; on a host
//! build they are kept under the system temporary directory, per process.
//!
//! On Android the credential is sealed under the Keystore key and kept as an
//! owner-only file in the container's no-backup directory. iOS has no device
//! platform module yet, so it has no vault and sign-in there is
//! `MobileError::SecureStorageUnavailable`. A host build (tests, a developer
//! run) keeps the credential sealed in this process's memory only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(not(target_os = "ios"))]
mod pins {
    use std::path::{Path, PathBuf};

    use systemprompt_device::client::ManifestKey;
    use systemprompt_device::secure::{ensure_private_dir, read_optional, write_private};
    use systemprompt_harness::client::sign_in::KeyPins;

    const EXTENSION: &str = "pin";

    #[derive(Debug)]
    pub(crate) struct FilePins {
        directory: PathBuf,
    }

    impl FilePins {
        pub(crate) const fn new(directory: PathBuf) -> Self {
            Self { directory }
        }

        fn file(&self, instance: &str) -> PathBuf {
            let mut name = String::with_capacity(instance.len() * 2 + 4);
            for byte in instance.as_bytes() {
                name.push_str(&format!("{byte:02x}"));
            }
            self.directory
                .join(Path::new(&name).with_extension(EXTENSION))
        }
    }

    impl KeyPins for FilePins {
        fn pinned(&self, instance: &str) -> Option<ManifestKey> {
            let kept = read_optional(&self.file(instance))
                .inspect_err(
                    |error| tracing::warn!(%error, "a pinned manifest key could not be read"),
                )
                .ok()??;
            let text = std::str::from_utf8(&kept).ok()?;
            ManifestKey::from_base64(text.trim())
                .inspect_err(|error| tracing::warn!(%error, "a pinned manifest key is not a key"))
                .ok()
        }

        fn pin(&self, instance: &str, key: &ManifestKey) {
            let written = ensure_private_dir(&self.directory)
                .and_then(|()| write_private(&self.file(instance), key.to_base64().as_bytes()));
            if let Err(error) = written {
                tracing::warn!(%error, "a manifest key could not be pinned");
            }
        }
    }
}

#[cfg(target_os = "android")]
mod android {
    use std::sync::Arc;

    use systemprompt_device::platform::android::SealedFileStore;
    use systemprompt_device::protocol::Pat;
    use systemprompt_device::secure::SecureError;
    use systemprompt_harness::client::sign_in::{CredentialVault, KeyPins, VaultError};

    use super::pins::FilePins;
    use crate::platform::DeviceSlice;

    const PINS: &str = "key-pins";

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

    pub(crate) fn key_pins(device: &DeviceSlice, _app_id: &str) -> Arc<dyn KeyPins> {
        Arc::new(FilePins::new(device.dirs().files().join(PINS)))
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use std::sync::Arc;

    use systemprompt_harness::client::sign_in::{CredentialVault, KeyPins, MemoryPins};

    use crate::platform::DeviceSlice;

    pub(crate) fn key_pins(_device: &DeviceSlice, _app_id: &str) -> Arc<dyn KeyPins> {
        Arc::new(MemoryPins::default())
    }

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
    use systemprompt_harness::client::sign_in::{
        CredentialVault, KeyPins, MemoryStore, SealedVault,
    };

    use super::pins::FilePins;
    use crate::platform::DeviceSlice;

    pub(crate) fn key_pins(_device: &DeviceSlice, app_id: &str) -> Arc<dyn KeyPins> {
        let process = format!("systemprompt-mobile-{}-{app_id}", std::process::id());
        Arc::new(FilePins::new(
            std::env::temp_dir().join(process).join("key-pins"),
        ))
    }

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

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; iOS records no fingerprint"
    )]
    pub(crate) fn device_fingerprint(_device: &DeviceSlice) -> Option<String> {
        Some(format!("host-{}", std::process::id()))
    }
}

#[cfg(target_os = "android")]
pub(crate) use android::{credential_vault, device_fingerprint, key_pins};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) use host::{credential_vault, device_fingerprint, key_pins};
#[cfg(target_os = "ios")]
pub(crate) use ios::{credential_vault, device_fingerprint, key_pins};
