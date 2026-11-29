//! iOS: the app's Keychain through the safe `security-framework` bindings,
//! and the Unix owner-only files inside the app container. Generic password
//! items hold the credentials and, one per app id, the sealing key. No
//! `unsafe` here.
//!
//! An app has no machine-wide directory: both bases are the container's
//! `Library/Application Support`, under the `HOME` the system gives the app.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod keychain;
mod sealer;

use std::fs::{File, Metadata};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use zeroize::Zeroizing;

pub use sealer::KeychainSealer;

use crate::platform::dirs::{DirsError, Environment};
use crate::platform::{CredentialStore, Platform, unix};
use crate::secure::{Sealer, SecureError};

#[derive(Debug)]
struct AppKeychain;

impl CredentialStore for AppKeychain {
    fn name(&self) -> &'static str {
        "app-keychain"
    }

    fn store(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), SecureError> {
        keychain::set(service, account, secret).map_err(keychain::keystore)
    }

    fn load(
        &self,
        service: &str,
        account: &str,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, SecureError> {
        keychain::read(service, account).map_err(keychain::keystore)
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), SecureError> {
        keychain::remove(service, account).map_err(keychain::keystore)
    }
}

pub(crate) struct Ios;

impl Platform for Ios {
    fn sealer(app_id: &str) -> Arc<dyn Sealer> {
        Arc::new(KeychainSealer::new(app_id))
    }

    fn credential_store() -> Result<Arc<dyn CredentialStore>, SecureError> {
        Ok(Arc::new(AppKeychain))
    }

    fn is_link(metadata: &Metadata) -> bool {
        unix::is_link(metadata)
    }

    fn create_owner_only(path: &Path) -> Result<File, SecureError> {
        unix::create_owner_only(path)
    }

    fn open_unfollowed(path: &Path) -> Result<Option<File>, SecureError> {
        unix::open_unfollowed(path)
    }

    fn replace(staged: &Path, path: &Path) -> Result<(), SecureError> {
        unix::replace(staged, path)
    }

    fn verify_owner_only(path: &Path) -> Result<(), SecureError> {
        unix::verify_owner_only(path)
    }

    fn restrict_directory(path: &Path) -> Result<(), SecureError> {
        unix::restrict_directory(path)
    }

    fn local_data_dir(environment: &Environment<'_>) -> Result<PathBuf, DirsError> {
        Ok(environment
            .home()?
            .join("Library")
            .join("Application Support"))
    }

    fn machine_data_dir(environment: &Environment<'_>) -> Result<PathBuf, DirsError> {
        Self::local_data_dir(environment)
    }
}
