//! The Android credential store and the install id, both files under the
//! container's no-backup directory.
//!
//! Android has no per-app secret store that takes arbitrary bytes, so an entry
//! is sealed under the Keystore key and its ciphertext kept owner-only, one
//! file per `(service, account)`. The install id is a random UUID minted on
//! the first launch; it feeds the device fingerprint, so a reinstall or a
//! restore onto another phone is a new device.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use zeroize::Zeroizing;

use super::app_dirs::AppDirs;
use crate::platform::CredentialStore;
use crate::protocol::ids::InstallId;
use crate::secure::{
    Sealer, SecureError, ensure_private_dir, read_optional, remove_if_exists, write_private,
};

/// Secrets addressed by `(service, account)`, sealed and kept as owner-only
/// files in the container.
pub struct SealedFileStore {
    dirs: AppDirs,
    sealer: Arc<dyn Sealer>,
}

impl fmt::Debug for SealedFileStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SealedFileStore")
            .field("directory", &self.dirs.credentials())
            .field("sealer", &self.sealer)
            .finish()
    }
}

impl SealedFileStore {
    #[must_use]
    pub fn new(dirs: AppDirs, sealer: Arc<dyn Sealer>) -> Self {
        Self { dirs, sealer }
    }

    pub fn store(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), SecureError> {
        let sealed = self.sealer.seal(secret)?;
        ensure_private_dir(&self.dirs.credentials())?;
        write_private(&self.dirs.credential_file(service, account), &sealed)
    }

    pub fn load(
        &self,
        service: &str,
        account: &str,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, SecureError> {
        read_optional(&self.dirs.credential_file(service, account))?
            .map(|sealed| self.sealer.open(&sealed))
            .transpose()
    }

    pub fn delete(&self, service: &str, account: &str) -> Result<(), SecureError> {
        remove_if_exists(&self.dirs.credential_file(service, account)).map(|_existed| ())
    }
}

impl CredentialStore for SealedFileStore {
    fn name(&self) -> &'static str {
        "android-keystore-sealed-files"
    }

    fn store(&self, service: &str, account: &str, secret: &[u8]) -> Result<(), SecureError> {
        Self::store(self, service, account, secret)
    }

    fn load(
        &self,
        service: &str,
        account: &str,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, SecureError> {
        Self::load(self, service, account)
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), SecureError> {
        Self::delete(self, service, account)
    }
}

pub fn install_id(dirs: &AppDirs) -> Result<InstallId, SecureError> {
    let path = dirs.install_id_file();
    if let Some(recorded) = read_optional(&path)? {
        return std::str::from_utf8(&recorded)
            .ok()
            .and_then(|text| uuid::Uuid::try_parse(text.trim()).ok())
            .map(|id| InstallId::new(id.hyphenated().to_string()))
            .ok_or_else(|| {
                SecureError::rejected("the install id file does not hold an install id")
            });
    }
    let minted = uuid::Uuid::new_v4().hyphenated().to_string();
    ensure_private_dir(dirs.no_backup())?;
    write_private(&path, minted.as_bytes())?;
    Ok(InstallId::new(minted))
}
