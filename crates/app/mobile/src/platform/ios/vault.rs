//! The credential vault on iOS: one Keychain item per instance address, and
//! beside it a second for the person's UI-session refresh token when one is
//! held.
//!
//! The Keychain is the store and does its own sealing, so each credential is
//! kept as the item's data. It never leaves the core: the vault is handed to
//! the sign-in machine and no exported call reads it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use security_framework::base::Error;
use systemprompt_device::protocol::{Pat, RefreshToken};
use systemprompt_harness::client::sign_in::{CredentialVault, VaultError};

use super::keychain::{Keychain, unavailable_now};

const SESSION: &str = "session";
const PERSON: &str = "person";

#[derive(Debug)]
pub(crate) struct KeychainVault {
    keychain: Keychain,
}

impl KeychainVault {
    pub(crate) const fn new(keychain: Keychain) -> Self {
        Self { keychain }
    }
}

fn account(instance: &str) -> String {
    format!("{SESSION} {instance}")
}

fn person_account(instance: &str) -> String {
    format!("{PERSON} {instance}")
}

fn failed(error: &Error, otherwise: VaultError) -> VaultError {
    if unavailable_now(error) {
        VaultError::Unavailable
    } else {
        tracing::warn!(code = error.code(), %otherwise, "a Keychain credential call failed");
        otherwise
    }
}

impl CredentialVault for KeychainVault {
    fn keep(&self, instance: &str, pat: &Pat) -> Result<(), VaultError> {
        self.keychain
            .write(&account(instance), pat.expose().as_bytes())
            .map_err(|error| failed(&error, VaultError::Write))
    }

    fn open(&self, instance: &str) -> Result<Option<Pat>, VaultError> {
        let Some(kept) = self
            .keychain
            .read(&account(instance))
            .map_err(|error| failed(&error, VaultError::Unreadable))?
        else {
            return Ok(None);
        };
        let text = std::str::from_utf8(&kept).map_err(|_not_text| VaultError::Unreadable)?;
        Pat::new(text)
            .map(Some)
            .map_err(|_not_a_pat| VaultError::Unreadable)
    }

    fn forget(&self, instance: &str) -> Result<(), VaultError> {
        self.keychain
            .remove(&account(instance))
            .map_err(|error| failed(&error, VaultError::Write))
    }

    fn keep_person(&self, instance: &str, refresh: &RefreshToken) -> Result<(), VaultError> {
        self.keychain
            .write(&person_account(instance), refresh.expose().as_bytes())
            .map_err(|error| failed(&error, VaultError::Write))
    }

    fn open_person(&self, instance: &str) -> Result<Option<RefreshToken>, VaultError> {
        let Some(kept) = self
            .keychain
            .read(&person_account(instance))
            .map_err(|error| failed(&error, VaultError::Unreadable))?
        else {
            return Ok(None);
        };
        let text = std::str::from_utf8(&kept).map_err(|_not_text| VaultError::Unreadable)?;
        RefreshToken::new(text)
            .map(Some)
            .map_err(|_not_a_token| VaultError::Unreadable)
    }

    fn forget_person(&self, instance: &str) -> Result<(), VaultError> {
        self.keychain
            .remove(&person_account(instance))
            .map_err(|error| failed(&error, VaultError::Write))
    }
}
