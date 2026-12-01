//! The managed configuration a device-management console gives the app, as
//! the app reads it from the platform (Android's application restrictions):
//! the instance it starts at, the manifest key that instance must sign with,
//! and whether any other instance may be used. The core enforces all three;
//! the app only passes the values in.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_device::client::ManifestKey;
use systemprompt_harness::client::sign_in::{
    KeyPins, LockedTo, ManagedConfiguration, PinError, Unmanaged,
};
use url::Url;

use crate::address::CleartextPolicy;
use crate::error::MobileError;

/// The managed configuration, as the platform hands it over.
///
/// `default_instance` is the instance's address; `pinned_manifest_key` is
/// its manifest signing key in standard base64, as `/v1/bridge/pubkey`
/// serves it. With `other_instances_allowed` false the app is locked to
/// `default_instance`. An app no console manages passes no configuration.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ManagedConfig {
    pub default_instance: Option<String>,
    pub pinned_manifest_key: Option<String>,
    pub other_instances_allowed: bool,
}

/// Why a managed configuration cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ManagedConfigFault {
    /// Other instances are not allowed, but no default instance is named.
    LockWithoutInstance,
    /// A manifest key is pinned, but no default instance is named for it.
    KeyWithoutInstance,
    /// The pinned manifest key is not a base64 key of 32 bytes.
    UnreadableKey,
}

/// A managed configuration that has been checked: the instance in the form
/// sign-in keys its pins by, the key that instance must sign with, and
/// whether the app is locked to it.
#[derive(Debug, Clone)]
pub(crate) struct Managed {
    instance: Option<String>,
    key: Option<ManifestKey>,
    locked: bool,
}

impl Managed {
    pub(crate) const fn unmanaged() -> Self {
        Self {
            instance: None,
            key: None,
            locked: false,
        }
    }

    pub(crate) fn check(
        config: &ManagedConfig,
        cleartext: &CleartextPolicy,
    ) -> Result<Self, MobileError> {
        let invalid = |fault| MobileError::ManagedConfigurationInvalid { fault };
        let instance = match config.default_instance.as_deref() {
            Some(address) => {
                cleartext.check(address)?;
                Some(instance_key(address)?)
            },
            None => None,
        };
        if instance.is_none() && !config.other_instances_allowed {
            return Err(invalid(ManagedConfigFault::LockWithoutInstance));
        }
        let key = match config.pinned_manifest_key.as_deref() {
            Some(_) if instance.is_none() => {
                return Err(invalid(ManagedConfigFault::KeyWithoutInstance));
            },
            Some(encoded) => Some(
                ManifestKey::from_base64(encoded)
                    .map_err(|_unreadable| invalid(ManagedConfigFault::UnreadableKey))?,
            ),
            None => None,
        };
        Ok(Self {
            instance,
            key,
            locked: !config.other_instances_allowed,
        })
    }

    pub(crate) fn default_instance(&self) -> Option<String> {
        self.instance.clone()
    }

    pub(crate) fn lock(&self) -> Arc<dyn ManagedConfiguration> {
        match (&self.instance, self.locked) {
            (Some(instance), true) => Arc::new(LockedTo(instance.clone())),
            _ => Arc::new(Unmanaged),
        }
    }

    /// The pins sign-in reads, with the managed key written to the store
    /// before any discovery. A pin already kept for the instance under
    /// another key is replaced: the console's key is the one trusted.
    pub(crate) fn pins(&self, store: Arc<dyn KeyPins>) -> Result<Arc<dyn KeyPins>, MobileError> {
        let (Some(instance), Some(key)) = (&self.instance, &self.key) else {
            return Ok(store);
        };
        let kept = store
            .pinned(instance)
            .map_err(|_unreadable| MobileError::SecureStorageUnavailable)?;
        if kept.as_ref() != Some(key) {
            store
                .pin(instance, key)
                .map_err(|_unwritable| MobileError::SecureStorageUnavailable)?;
        }
        Ok(Arc::new(ManagedPins {
            store,
            instance: instance.clone(),
            key: key.clone(),
        }))
    }
}

/// The address as sign-in keys an instance: parsed, without its trailing
/// slash.
fn instance_key(address: &str) -> Result<String, MobileError> {
    let url = Url::parse(address.trim().trim_end_matches('/'))
        .map_err(|_unparsable| MobileError::InvalidAddress)?;
    if url.cannot_be_a_base() || url.host().is_none() {
        return Err(MobileError::InvalidAddress);
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

/// The key pins with the managed instance held to the managed key: it reads
/// as pinned whatever the store holds, and pinning any other key for it is
/// refused, so a changed key is never trusted on the device.
struct ManagedPins {
    store: Arc<dyn KeyPins>,
    instance: String,
    key: ManifestKey,
}

impl fmt::Debug for ManagedPins {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManagedPins")
            .field("instance", &self.instance)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

impl KeyPins for ManagedPins {
    fn pinned(&self, instance: &str) -> Result<Option<ManifestKey>, PinError> {
        if instance == self.instance {
            return Ok(Some(self.key.clone()));
        }
        self.store.pinned(instance)
    }

    fn pin(&self, instance: &str, key: &ManifestKey) -> Result<(), PinError> {
        if instance == self.instance && key != &self.key {
            return Err(PinError::Write);
        }
        self.store.pin(instance, key)
    }

    fn is_managed(&self, instance: &str) -> bool {
        instance == self.instance
    }
}
