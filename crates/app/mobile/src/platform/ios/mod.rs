//! iOS: the app's Keychain, this install's id and the app container.
//!
//! Every secret is a generic password item of the app's Keychain under one
//! service named from the app id ([`Keychain`]), readable once the device
//! has been unlocked after a restart and kept on this device only: neither
//! an encrypted backup nor a transfer to a new phone carries it. The
//! credential of each signed-in instance is one item, the install id
//! another. Pinned manifest keys are public and are plain owner-only files in
//! the container's `Library/Application Support/<app id>`.
//!
//! A Keychain item outlives the app, so a reinstall would find the last
//! install's credential and id. The container therefore holds a marker,
//! written once this install's id is kept: a container without it is a new
//! install, and opening the device slice there first removes every item of
//! the app's service. A backup restored onto another phone brings the marker
//! but no item, so that phone mints its own id and signs in again.
//!
//! No call here presents a system prompt: an item that cannot be read while
//! the device is locked is `MobileError::SecureStorageUnavailable`, and the
//! app retries after the next unlock.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod keychain;
mod vault;

use std::path::{Path, PathBuf};

use systemprompt_device::platform::{Environment, local_data_dir};
use systemprompt_device::protocol::ids::InstallId;
use systemprompt_device::secure::{ensure_private_dir, read_optional, write_private};

pub use keychain::Keychain;
pub(crate) use vault::KeychainVault;

use crate::error::MobileError;

const MARKER: &str = "installed";
const INSTALL_ID: &str = "install-id";
const PROBE: &str = "probe";

#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature is the platform contract; the Android start-up check can fail"
)]
pub fn prepare() -> Result<(), MobileError> {
    super::install_provider();
    Ok(())
}

/// The device slice on iOS: the app's Keychain, this install's id and the
/// container directory the core keeps its files in.
#[derive(Debug, Clone)]
pub struct DeviceSlice {
    data: PathBuf,
    keychain: Keychain,
    install_id: InstallId,
}

impl DeviceSlice {
    pub fn open(app_id: &str) -> Result<Self, MobileError> {
        let data = container(app_id)?;
        let keychain = Keychain::new(app_id);
        let marker = data.join(MARKER);
        let installed = read_optional(&marker)?.is_some();
        if !installed {
            keychain.clear().map_err(keychain::refusal)?;
        }
        let install_id = install_id(&keychain)?;
        if !installed {
            ensure_private_dir(&data)?;
            write_private(&marker, install_id.as_str().as_bytes())?;
        }
        Ok(Self {
            data,
            keychain,
            install_id,
        })
    }

    #[must_use]
    pub fn data(&self) -> &Path {
        &self.data
    }

    #[must_use]
    pub const fn keychain(&self) -> &Keychain {
        &self.keychain
    }

    #[must_use]
    pub const fn install_id(&self) -> &InstallId {
        &self.install_id
    }

    pub(crate) fn credential_vault(&self) -> KeychainVault {
        KeychainVault::new(self.keychain.clone())
    }
}

fn container(app_id: &str) -> Result<PathBuf, MobileError> {
    local_data_dir(&Environment::process())
        .map(|base| base.join(app_id))
        .map_err(|error| MobileError::internal(&error))
}

fn install_id(keychain: &Keychain) -> Result<InstallId, MobileError> {
    let kept = keychain.read(INSTALL_ID).map_err(keychain::refusal)?;
    if let Some(id) = kept
        .as_deref()
        .and_then(|bytes| std::str::from_utf8(bytes.as_slice()).ok())
        .and_then(|text| uuid::Uuid::try_parse(text.trim()).ok())
    {
        return Ok(InstallId::new(id.hyphenated().to_string()));
    }
    let minted = uuid::Uuid::new_v4().hyphenated().to_string();
    keychain
        .write(INSTALL_ID, minted.as_bytes())
        .map_err(keychain::refusal)?;
    Ok(InstallId::new(minted))
}

#[uniffi::export]
pub fn secure_storage_check(app_id: &str) -> Result<(), MobileError> {
    let keychain = Keychain::new(app_id);
    let probe = uuid::Uuid::new_v4().hyphenated().to_string();
    keychain
        .write(PROBE, probe.as_bytes())
        .map_err(keychain::refusal)?;
    let read = keychain.read(PROBE).map_err(keychain::refusal)?;
    keychain.remove(PROBE).map_err(keychain::refusal)?;
    if read.as_ref().map(|kept| kept.as_slice()) == Some(probe.as_bytes()) {
        Ok(())
    } else {
        tracing::warn!("the Keychain did not return the probe it kept");
        Err(MobileError::SecureStorageUnavailable)
    }
}
