//! The sealed credential vault and the person's keep over it.
//!
//! [`SealedVault`] seals each credential with the device's [`Sealer`] and keeps
//! only ciphertext in a [`SealedStore`]: the PAT under the instance address,
//! the person's refresh token under `person <address>`. [`VaultPersonKeep`] is
//! one instance's person entry of any [`CredentialVault`], as the device
//! crate's `PersonHold` keeps it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_device::accounts::{PersonKeep, PersonKeepError};
use systemprompt_device::protocol::{Pat, RefreshToken};
use systemprompt_device::secure::Sealer;

use super::platform::{CredentialVault, SealedStore, VaultError};

const PERSON: &str = "person";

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

impl SealedVault {
    fn seal(&self, key: &str, text: &str) -> Result<(), VaultError> {
        if !self.sealer.available() {
            return Err(VaultError::Unavailable);
        }
        let sealed = self
            .sealer
            .seal(text.as_bytes())
            .map_err(|_unsealable| VaultError::Unavailable)?;
        self.store.put(key, sealed)
    }

    fn unseal<T>(
        &self,
        key: &str,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Result<Option<T>, VaultError> {
        let Some(sealed) = self.store.get(key)? else {
            return Ok(None);
        };
        let plain = self
            .sealer
            .open(&sealed)
            .map_err(|_unopenable| VaultError::Unreadable)?;
        let text = std::str::from_utf8(&plain).map_err(|_not_text| VaultError::Unreadable)?;
        read(text).map(Some).ok_or(VaultError::Unreadable)
    }
}

fn person_key(instance: &str) -> String {
    format!("{PERSON} {instance}")
}

impl CredentialVault for SealedVault {
    fn keep(&self, instance: &str, pat: &Pat) -> Result<(), VaultError> {
        self.seal(instance, pat.expose())
    }

    fn open(&self, instance: &str) -> Result<Option<Pat>, VaultError> {
        self.unseal(instance, |text| Pat::new(text).ok())
    }

    fn forget(&self, instance: &str) -> Result<(), VaultError> {
        self.store.remove(instance)
    }

    fn keep_person(&self, instance: &str, refresh: &RefreshToken) -> Result<(), VaultError> {
        self.seal(&person_key(instance), refresh.expose())
    }

    fn open_person(&self, instance: &str) -> Result<Option<RefreshToken>, VaultError> {
        self.unseal(&person_key(instance), |text| RefreshToken::new(text).ok())
    }

    fn forget_person(&self, instance: &str) -> Result<(), VaultError> {
        self.store.remove(&person_key(instance))
    }
}

/// One instance's person entry of a [`CredentialVault`].
#[derive(Debug)]
pub struct VaultPersonKeep {
    vault: Arc<dyn CredentialVault>,
    instance: String,
}

impl VaultPersonKeep {
    #[must_use]
    pub fn new(vault: Arc<dyn CredentialVault>, instance: &str) -> Self {
        Self {
            vault,
            instance: instance.to_owned(),
        }
    }
}

const fn keep_error(error: VaultError) -> PersonKeepError {
    match error {
        VaultError::Unavailable => PersonKeepError::Unavailable,
        VaultError::Unreadable => PersonKeepError::Unreadable,
        VaultError::Write => PersonKeepError::Write,
    }
}

impl PersonKeep for VaultPersonKeep {
    fn keep(&self, refresh: &RefreshToken) -> Result<(), PersonKeepError> {
        self.vault
            .keep_person(&self.instance, refresh)
            .map_err(keep_error)
    }

    fn open(&self) -> Result<Option<RefreshToken>, PersonKeepError> {
        self.vault.open_person(&self.instance).map_err(keep_error)
    }

    fn forget(&self) -> Result<(), PersonKeepError> {
        self.vault.forget_person(&self.instance).map_err(keep_error)
    }
}
