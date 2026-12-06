//! What sign-in needs from each phone platform's device slice: the vault the
//! sealed credential is kept in, the file the pinned manifest keys are kept
//! in, and the device fingerprint the instance records.
//!
//! The fingerprint is the SHA-256 digest the instance's device records are
//! keyed by (`phone_fingerprint`), made from the install id, which itself
//! never leaves the device.
//!
//! A pinned key is public: it is kept as a plain owner-only file in the app
//! container, one per instance, not in the keystore. A host build keeps its
//! pins and a stable install id (what its device fingerprint is made from) in
//! the per-user data directory, or in the directory the caller names.
//!
//! On Android each credential (the PAT, and the person's UI-session refresh
//! token beside it) is sealed under the Keystore key and kept as an
//! owner-only file in the container's no-backup directory. On iOS it is an
//! item of the app's Keychain kept on this device only, and the install id
//! the device fingerprint is made from is another (`platform::ios`). A host
//! build (tests, a developer run) keeps the credential sealed in this
//! process's memory only.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#[cfg(target_os = "android")]
mod android {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use systemprompt_device::platform::android::SealedFileStore;
    use systemprompt_device::protocol::names::phone_fingerprint;
    use systemprompt_device::protocol::{Pat, RefreshToken};
    use systemprompt_device::secure::SecureError;
    use systemprompt_harness::client::sign_in::{CredentialVault, KeyPins, VaultError};

    use crate::app::pins::FilePins;
    use crate::platform::DeviceSlice;

    const PINS: &str = "key-pins";

    const SERVICE: &str = "systemprompt-mobile-session";
    const PERSON_SERVICE: &str = "systemprompt-mobile-person";

    #[derive(Debug)]
    struct FileVault {
        store: SealedFileStore,
    }

    impl FileVault {
        fn put(&self, service: &str, instance: &str, text: &str) -> Result<(), VaultError> {
            self.store
                .store(service, instance, text.as_bytes())
                .map_err(written)
        }

        fn get<T>(
            &self,
            service: &str,
            instance: &str,
            read: impl FnOnce(&str) -> Option<T>,
        ) -> Result<Option<T>, VaultError> {
            let Some(plain) = self.store.load(service, instance).map_err(opened)? else {
                return Ok(None);
            };
            let text = std::str::from_utf8(&plain).map_err(|_not_text| VaultError::Unreadable)?;
            read(text).map(Some).ok_or(VaultError::Unreadable)
        }
    }

    impl CredentialVault for FileVault {
        fn keep(&self, instance: &str, pat: &Pat) -> Result<(), VaultError> {
            self.put(SERVICE, instance, pat.expose())
        }

        fn open(&self, instance: &str) -> Result<Option<Pat>, VaultError> {
            self.get(SERVICE, instance, |text| Pat::new(text).ok())
        }

        fn forget(&self, instance: &str) -> Result<(), VaultError> {
            self.store.delete(SERVICE, instance).map_err(written)
        }

        fn keep_person(&self, instance: &str, refresh: &RefreshToken) -> Result<(), VaultError> {
            self.put(PERSON_SERVICE, instance, refresh.expose())
        }

        fn open_person(&self, instance: &str) -> Result<Option<RefreshToken>, VaultError> {
            self.get(PERSON_SERVICE, instance, |text| {
                RefreshToken::new(text).ok()
            })
        }

        fn forget_person(&self, instance: &str) -> Result<(), VaultError> {
            self.store.delete(PERSON_SERVICE, instance).map_err(written)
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
        reason = "the signature is the platform contract; a build without a vault returns none"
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
    pub(crate) fn device_fingerprint(device: &DeviceSlice, _data: Option<&Path>) -> Option<String> {
        Some(phone_fingerprint(device.install_id()))
    }

    pub(crate) const fn data_dir(_app_id: &str) -> Option<PathBuf> {
        None
    }

    pub(crate) fn key_pins(device: &DeviceSlice, _data: Option<&Path>) -> Arc<dyn KeyPins> {
        Arc::new(FilePins::new(device.dirs().files().join(PINS)))
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use systemprompt_device::protocol::names::phone_fingerprint;
    use systemprompt_harness::client::sign_in::{CredentialVault, KeyPins};

    use crate::app::pins::FilePins;
    use crate::platform::DeviceSlice;

    const PINS: &str = "key-pins";

    pub(crate) fn key_pins(device: &DeviceSlice, data: Option<&Path>) -> Arc<dyn KeyPins> {
        let base = data.unwrap_or_else(|| device.data());
        Arc::new(FilePins::new(base.join(PINS)))
    }

    pub(crate) const fn data_dir(_app_id: &str) -> Option<PathBuf> {
        None
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; a build without a vault returns none"
    )]
    pub(crate) fn credential_vault(device: &DeviceSlice) -> Option<Arc<dyn CredentialVault>> {
        Some(Arc::new(device.credential_vault()))
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; a host build without a data directory records none"
    )]
    pub(crate) fn device_fingerprint(device: &DeviceSlice, _data: Option<&Path>) -> Option<String> {
        Some(phone_fingerprint(device.install_id()))
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod host {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use systemprompt_device::platform::{DataRoot, Environment, RootName};
    use systemprompt_device::protocol::ids::InstallId;
    use systemprompt_device::protocol::names::phone_fingerprint;
    use systemprompt_device::secure::{
        MemorySealer, ensure_private_dir, read_optional, write_private,
    };
    use systemprompt_harness::client::sign_in::{
        CredentialVault, KeyPins, MemoryPins, MemoryStore, SealedVault,
    };

    use crate::app::pins::FilePins;
    use crate::platform::DeviceSlice;

    const INSTALL_ID: &str = "install-id";
    const PINS: &str = "key-pins";

    pub(crate) fn data_dir(app_id: &str) -> Option<PathBuf> {
        let name = RootName::new("systemprompt", "mobile", None).ok()?;
        DataRoot::for_user(&Environment::process(), &name)
            .inspect_err(|error| tracing::warn!(%error, "no per-user data directory"))
            .ok()
            .map(|root| root.data().join(app_id))
    }

    pub(crate) fn key_pins(_device: &DeviceSlice, data: Option<&Path>) -> Arc<dyn KeyPins> {
        match data {
            Some(data) => Arc::new(FilePins::new(data.join(PINS))),
            None => Arc::new(MemoryPins::default()),
        }
    }

    pub(crate) fn device_fingerprint(_device: &DeviceSlice, data: Option<&Path>) -> Option<String> {
        let path = data?.join(INSTALL_ID);
        let kept = read_optional(&path)
            .inspect_err(|error| tracing::warn!(%error, "the install id could not be read"))
            .ok()?;
        if let Some(id) = kept
            .as_deref()
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| uuid::Uuid::try_parse(text.trim()).ok())
        {
            return Some(fingerprint_of(id));
        }
        let minted = uuid::Uuid::new_v4();
        let parent = path.parent()?;
        ensure_private_dir(parent)
            .and_then(|()| write_private(&path, minted.hyphenated().to_string().as_bytes()))
            .inspect_err(|error| tracing::warn!(%error, "the install id could not be kept"))
            .ok()?;
        Some(fingerprint_of(minted))
    }

    fn fingerprint_of(install: uuid::Uuid) -> String {
        phone_fingerprint(&InstallId::new(install.hyphenated().to_string()))
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is the platform contract; a build without a vault returns none"
    )]
    pub(crate) fn credential_vault(_device: &DeviceSlice) -> Option<Arc<dyn CredentialVault>> {
        Some(Arc::new(SealedVault::new(
            Arc::new(MemorySealer::for_tests()),
            Arc::new(MemoryStore::default()),
        )))
    }
}

#[cfg(target_os = "android")]
pub(crate) use android::{credential_vault, data_dir, device_fingerprint, key_pins};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) use host::{credential_vault, data_dir, device_fingerprint, key_pins};
#[cfg(target_os = "ios")]
pub(crate) use ios::{credential_vault, data_dir, device_fingerprint, key_pins};
