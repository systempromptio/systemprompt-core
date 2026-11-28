//! The platform contract for Android, the container's directories once
//! [`super::initialise`] has run, and this install's id recorded in the
//! container's no-backup directory: the source of the device fingerprint.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::{File, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::app_dirs::AppDirs;
use super::cipher::{KeyProtection, KeySpec};
use super::credentials::{SealedFileStore, install_id};
use super::keystore::JniKeystore;
use super::runtime::runtime;
use super::sealer::KeystoreSealer;
use crate::platform::dirs::{DirsError, Environment};
use crate::platform::{CredentialStore, Platform, unix};
use crate::protocol::ids::InstallId;
use crate::secure::{Sealer, SecureError};

const CREDENTIAL_STORE_APP: &str = "credential store";

#[must_use]
pub fn app_dirs() -> Option<&'static AppDirs> {
    runtime().map(super::runtime::Runtime::dirs)
}

fn uninitialised() -> SecureError {
    SecureError::Unavailable {
        source: io::Error::other("the Android platform was not initialised"),
    }
}

pub fn platform_install_id() -> Result<InstallId, SecureError> {
    app_dirs().ok_or_else(uninitialised).and_then(install_id)
}

pub(crate) struct Android;

impl Platform for Android {
    fn sealer(app_id: &str) -> Arc<dyn Sealer> {
        Arc::new(KeystoreSealer::new(
            KeySpec::new(app_id, KeyProtection::Device),
            JniKeystore::default(),
        ))
    }

    fn credential_store() -> Result<Arc<dyn CredentialStore>, SecureError> {
        let dirs = app_dirs().ok_or_else(uninitialised)?;
        Ok(Arc::new(SealedFileStore::new(
            dirs.clone(),
            Self::sealer(CREDENTIAL_STORE_APP),
        )))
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

    // Why: an app has no home directory or environment of its own; its base
    // is the container directory the application `Context` named, and before
    // `initialise` none is known.
    fn local_data_dir(_environment: &Environment<'_>) -> Result<PathBuf, DirsError> {
        app_dirs()
            .map(|dirs| dirs.data_base().to_path_buf())
            .ok_or(DirsError::NoHome)
    }

    fn machine_data_dir(environment: &Environment<'_>) -> Result<PathBuf, DirsError> {
        Self::local_data_dir(environment)
    }
}
