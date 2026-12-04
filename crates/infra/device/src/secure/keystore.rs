//! Secrets kept in a secret store: by default the OS credential store of the
//! platform (the Windows Credential Manager, the macOS login keychain, and on
//! Linux the Secret Service or, without one, the kernel keyring of the
//! session). Where a machine has none of them the store does not open and the
//! caller keeps the secret in memory; there is never a plaintext file. A
//! composing host may hand in any other [`SecretStore`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use zeroize::Zeroizing;

use crate::platform::{Native, Platform, SecretStore};
use crate::secure::error::SecureError;

/// A secret store addressed by `(service, account)`. The caller derives the
/// service from the build's identity, so brands and channels never share an
/// entry.
pub struct Keystore {
    store: Arc<dyn SecretStore>,
}

impl fmt::Debug for Keystore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keystore")
            .field("backend", &self.store.name())
            .finish()
    }
}

impl Keystore {
    pub const fn new(store: Arc<dyn SecretStore>) -> Self {
        Self { store }
    }

    pub fn platform() -> Result<Self, SecureError> {
        Native::credential_store().map(Self::new)
    }

    pub fn store(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), SecureError> {
        self.store.store(service, account, secret)
    }

    pub fn load(
        &self,
        service: &str,
        account: &str,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, SecureError> {
        self.store.load(service, account)
    }

    pub fn delete(&self, service: &str, account: &str) -> Result<(), SecureError> {
        self.store.delete(service, account)
    }
}
