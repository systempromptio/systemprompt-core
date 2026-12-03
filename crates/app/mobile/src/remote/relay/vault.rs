//! The paired desktop kept in the phone's secret storage.
//!
//! [`SealedDesktopVault`] writes one [`KeptDesktop`] as one secret of a
//! [`SealedStore`]: on Android the sealed-file store under the Keystore key,
//! on iOS an item of the app's Keychain kept on this device only, and on a
//! host build this process's memory (see `App::remote_control`). The secret
//! is a versioned byte record: the desktop's public key, the phone's secret
//! key, then the instance, the relay credential and the relay device id, each
//! length-prefixed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_harness::client::sign_in::{SealedStore, VaultError};
use systemprompt_identifiers::DeviceId;
use systemprompt_remote::keys::{KEY_LENGTH, KeyPair, PublicKey, SecretKey};

use super::kept::{DesktopVault, KeptDesktop};
use crate::remote::link::LinkFault;

pub const PAIRING_KEY: &str = "remote-desktop";
const MAGIC: &[u8; 4] = b"SPD1";

/// A [`DesktopVault`] over the platform's sealed secret storage.
pub struct SealedDesktopVault {
    store: Arc<dyn SealedStore>,
}

impl fmt::Debug for SealedDesktopVault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SealedDesktopVault")
            .field("store", &self.store)
            .finish()
    }
}

impl SealedDesktopVault {
    #[must_use]
    pub fn new(store: Arc<dyn SealedStore>) -> Self {
        Self { store }
    }
}

fn vault_fault(error: &VaultError) -> LinkFault {
    tracing::warn!(%error, "the paired desktop's secret storage failed");
    LinkFault::Vault
}

impl DesktopVault for SealedDesktopVault {
    fn keep(&self, desktop: &KeptDesktop) -> Result<(), LinkFault> {
        self.store
            .put(PAIRING_KEY, encode(desktop))
            .map_err(|error| vault_fault(&error))
    }

    fn open(&self) -> Result<Option<KeptDesktop>, LinkFault> {
        let Some(bytes) = self
            .store
            .get(PAIRING_KEY)
            .map_err(|error| vault_fault(&error))?
        else {
            return Ok(None);
        };
        decode(&bytes).map(Some).ok_or(LinkFault::Vault)
    }

    fn forget(&self) -> Result<(), LinkFault> {
        self.store
            .remove(PAIRING_KEY)
            .map_err(|error| vault_fault(&error))
    }
}

fn push_field(out: &mut Vec<u8>, field: &[u8]) {
    let length = u32::try_from(field.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(field);
}

#[must_use]
pub(super) fn encode(desktop: &KeptDesktop) -> Vec<u8> {
    let mut out = Vec::with_capacity(128 + desktop.credential.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(desktop.desktop_key.as_bytes());
    out.extend_from_slice(desktop.phone_key.secret.as_bytes());
    push_field(&mut out, desktop.instance.as_bytes());
    push_field(&mut out, desktop.credential.as_bytes());
    push_field(
        &mut out,
        desktop
            .device
            .as_ref()
            .map_or("", DeviceId::as_str)
            .as_bytes(),
    );
    out
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    const fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        if self.0.len() < count {
            return None;
        }
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        Some(head)
    }

    fn text(&mut self) -> Option<String> {
        let length = u32::from_be_bytes(self.take(4)?.try_into().ok()?);
        let bytes = self.take(usize::try_from(length).ok()?)?;
        String::from_utf8(bytes.to_vec()).ok()
    }
}

#[must_use]
pub(super) fn decode(bytes: &[u8]) -> Option<KeptDesktop> {
    let mut reader = Reader(bytes);
    if reader.take(MAGIC.len())? != MAGIC {
        return None;
    }
    let desktop_key = PublicKey::from_slice(reader.take(KEY_LENGTH)?)?;
    let secret = SecretKey::from_slice(reader.take(KEY_LENGTH)?)?;
    let phone_key = KeyPair::from_secret(secret).ok()?;
    let instance = reader.text()?;
    let credential = reader.text()?;
    let device = reader.text()?;
    if !reader.0.is_empty() {
        return None;
    }
    Some(KeptDesktop {
        instance,
        desktop_key,
        phone_key,
        credential,
        device: DeviceId::try_new(device).ok(),
    })
}
