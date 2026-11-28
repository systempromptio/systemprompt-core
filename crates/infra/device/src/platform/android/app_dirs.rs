//! The app container's directories, as the application `Context` names
//! them, and where this crate keeps its files inside them.
//!
//! Everything the crate writes lives under `getNoBackupFilesDir()`: a sealed
//! value opens only under a Keystore key of this install, which neither a
//! cloud backup nor a device-to-device transfer carries, so a backed-up copy
//! could never open and a restored install id would claim another device's
//! identity. The core's other data is synchronised from the instance again.
//! A phone has no machine scope beside the app, so that directory is the
//! machine base too.
//!
//! A credential entry's file is named by the SHA-256 of the service's length,
//! the service and the account, so no service or account text reaches the
//! file system and no two entries share a file.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use crate::platform::dirs::DirsError;
use crate::protocol::names::sha256_hex;

const CREDENTIALS: &str = "credentials";
const INSTALL_ID: &str = "install-id";
const SEALED_EXTENSION: &str = "sealed";

/// The three directories of the app container the platform uses, each
/// absolute.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AppDirs {
    files: PathBuf,
    cache: PathBuf,
    no_backup: PathBuf,
}

fn absolute(path: PathBuf, variable: &'static str) -> Result<PathBuf, DirsError> {
    if path.is_absolute() {
        Ok(path)
    } else {
        Err(DirsError::NotAbsolute { variable })
    }
}

impl AppDirs {
    pub fn new(files: PathBuf, cache: PathBuf, no_backup: PathBuf) -> Result<Self, DirsError> {
        Ok(Self {
            files: absolute(files, "Context.getFilesDir()")?,
            cache: absolute(cache, "Context.getCacheDir()")?,
            no_backup: absolute(no_backup, "Context.getNoBackupFilesDir()")?,
        })
    }

    #[must_use]
    pub fn files(&self) -> &Path {
        &self.files
    }

    #[must_use]
    pub fn cache(&self) -> &Path {
        &self.cache
    }

    #[must_use]
    pub fn no_backup(&self) -> &Path {
        &self.no_backup
    }

    #[must_use]
    pub fn data_base(&self) -> &Path {
        &self.no_backup
    }

    #[must_use]
    pub fn credentials(&self) -> PathBuf {
        self.no_backup.join(CREDENTIALS)
    }

    #[must_use]
    pub fn credential_file(&self, service: &str, account: &str) -> PathBuf {
        let mut named = Vec::with_capacity(8 + service.len() + account.len());
        named.extend_from_slice(&(service.len() as u64).to_be_bytes());
        named.extend_from_slice(service.as_bytes());
        named.extend_from_slice(account.as_bytes());
        self.credentials()
            .join(format!("{}.{SEALED_EXTENSION}", sha256_hex(&named)))
    }

    #[must_use]
    pub fn install_id_file(&self) -> PathBuf {
        self.no_backup.join(INSTALL_ID)
    }
}
