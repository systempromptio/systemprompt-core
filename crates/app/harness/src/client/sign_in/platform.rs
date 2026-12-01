//! The platform capabilities sign-in needs.
//!
//! They are traits the binding layer implements: the keystore that keeps the
//! sealed credential, the pinned manifest keys, the managed configuration, the
//! instance's passkey ceremony, and where the phone member policy is read from.
//!
//! The keystore is the device's [`Sealer`] contract over a byte store, so a
//! phone supplies its platform sealer and app-private storage and a test
//! supplies `MemorySealer::for_tests` and [`MemoryStore`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use parking_lot::Mutex;
use systemprompt_device::client::ManifestKey;
use systemprompt_device::protocol::Pat;
use systemprompt_device::protocol::manifest::Manifest;
use systemprompt_device::secure::Sealer;
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use url::Url;

/// Why the credential store could not do what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum VaultError {
    #[error("the platform keystore cannot be used")]
    Unavailable,
    #[error("the kept credential does not open on this device")]
    Unreadable,
    #[error("the credential store could not be written")]
    Write,
}

/// Keeps one sealed credential per instance address.
pub trait CredentialVault: Send + Sync + fmt::Debug {
    fn keep(&self, instance: &str, pat: &Pat) -> Result<(), VaultError>;
    fn open(&self, instance: &str) -> Result<Option<Pat>, VaultError>;
    fn forget(&self, instance: &str) -> Result<(), VaultError>;
}

/// Where sealed bytes are kept: app-private storage on a phone.
pub trait SealedStore: Send + Sync + fmt::Debug {
    fn put(&self, key: &str, sealed: Vec<u8>) -> Result<(), VaultError>;
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, VaultError>;
    fn remove(&self, key: &str) -> Result<(), VaultError>;
}

/// A [`SealedStore`] in this process's memory.
#[derive(Debug, Default)]
pub struct MemoryStore {
    entries: Mutex<HashMap<String, Vec<u8>>>,
}

impl MemoryStore {
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.lock().len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.lock().is_empty()
    }
}

impl SealedStore for MemoryStore {
    fn put(&self, key: &str, sealed: Vec<u8>) -> Result<(), VaultError> {
        self.entries.lock().insert(key.to_owned(), sealed);
        Ok(())
    }

    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, VaultError> {
        Ok(self.entries.lock().get(key).cloned())
    }

    fn remove(&self, key: &str) -> Result<(), VaultError> {
        self.entries.lock().remove(key);
        Ok(())
    }
}

/// The credential sealed by the device's [`Sealer`] and kept in a
/// [`SealedStore`]. Nothing but ciphertext reaches the store.
#[derive(Debug)]
pub struct SealedVault {
    sealer: Arc<dyn Sealer>,
    store: Arc<dyn SealedStore>,
}

impl SealedVault {
    #[must_use]
    pub fn new(sealer: Arc<dyn Sealer>, store: Arc<dyn SealedStore>) -> Self {
        Self { sealer, store }
    }
}

impl CredentialVault for SealedVault {
    fn keep(&self, instance: &str, pat: &Pat) -> Result<(), VaultError> {
        if !self.sealer.available() {
            return Err(VaultError::Unavailable);
        }
        let sealed = self
            .sealer
            .seal(pat.expose().as_bytes())
            .map_err(|_unsealable| VaultError::Unavailable)?;
        self.store.put(instance, sealed)
    }

    fn open(&self, instance: &str) -> Result<Option<Pat>, VaultError> {
        let Some(sealed) = self.store.get(instance)? else {
            return Ok(None);
        };
        let plain = self
            .sealer
            .open(&sealed)
            .map_err(|_unopenable| VaultError::Unreadable)?;
        let text = std::str::from_utf8(&plain).map_err(|_not_text| VaultError::Unreadable)?;
        Pat::new(text)
            .map(Some)
            .map_err(|_not_a_pat| VaultError::Unreadable)
    }

    fn forget(&self, instance: &str) -> Result<(), VaultError> {
        self.store.remove(instance)
    }
}

/// Why the pinned manifest key could not be read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PinError {
    #[error("the pinned manifest key is kept but does not read back")]
    Unreadable,
    #[error("the manifest key could not be pinned")]
    Write,
}

/// The manifest key pinned for each instance on first use.
///
/// An absent pin is `Ok(None)`; a pin that is kept but does not read back is
/// `Err(PinError::Unreadable)`, never first use.
pub trait KeyPins: Send + Sync + fmt::Debug {
    fn pinned(&self, instance: &str) -> Result<Option<ManifestKey>, PinError>;
    fn pin(&self, instance: &str, key: &ManifestKey) -> Result<(), PinError>;

    fn is_managed(&self, _instance: &str) -> bool {
        false
    }
}

/// [`KeyPins`] in this process's memory.
#[derive(Debug, Default)]
pub struct MemoryPins {
    keys: Mutex<HashMap<String, ManifestKey>>,
}

impl KeyPins for MemoryPins {
    fn pinned(&self, instance: &str) -> Result<Option<ManifestKey>, PinError> {
        Ok(self.keys.lock().get(instance).cloned())
    }

    fn pin(&self, instance: &str, key: &ManifestKey) -> Result<(), PinError> {
        self.keys.lock().insert(instance.to_owned(), key.clone());
        Ok(())
    }
}

/// The device-management configuration of the app: an instance address it
/// is locked to, if any. A locked app signs in to that instance only.
pub trait ManagedConfiguration: Send + Sync + fmt::Debug {
    fn locked_instance(&self) -> Option<String>;
}

/// An app that no device management configured.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unmanaged;

impl ManagedConfiguration for Unmanaged {
    fn locked_instance(&self) -> Option<String> {
        None
    }
}

/// An app locked to one instance.
#[derive(Debug, Clone)]
pub struct LockedTo(pub String);

impl ManagedConfiguration for LockedTo {
    fn locked_instance(&self) -> Option<String> {
        Some(self.0.clone())
    }
}

/// The request the platform's passkey sheet is shown with. Every byte field
/// is `base64url` without padding, as `WebAuthn` carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyRequest {
    pub relying_party: String,
    pub challenge: String,
    pub allow_credentials: Vec<String>,
}

/// What the passkey sheet answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyResponse {
    pub raw_id: String,
    pub client_data_json: String,
    pub authenticator_data: String,
    pub signature: String,
    pub user_handle: Option<String>,
}

/// Why a passkey ceremony did not produce a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PasskeyFailure {
    #[error("the instance offers no passkey ceremony")]
    NotOffered,
    #[error("the instance refused the assertion")]
    Refused,
    #[error("the instance could not be reached")]
    Unreachable,
}

/// The instance side of a passkey sign-in: a ceremony request, and the
/// one-time code an accepted assertion is exchanged for.
///
/// The sign-in
/// machine offers the passkey path only when one is supplied. Held as
/// `dyn PasskeyAuthority` so each platform supplies its own ceremony.
#[async_trait::async_trait]
pub trait PasskeyAuthority: Send + Sync + fmt::Debug {
    async fn begin(&self, instance: &Url) -> Result<PasskeyRequest, PasskeyFailure>;

    async fn complete(
        &self,
        instance: &Url,
        response: PasskeyResponse,
    ) -> Result<String, PasskeyFailure>;
}

/// Where the phone member policy of a verified manifest is read from.
pub trait MemberPolicySource: Send + Sync + fmt::Debug {
    fn member_policy(&self, manifest: &Manifest) -> PhoneMemberPolicy;
}
