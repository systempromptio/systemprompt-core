//! Where the account store's bytes live.
//!
//! [`AccountStore`] moves the encoded store and nothing else: decoding,
//! versioning, normalising and sealing stay in this crate, so every backend
//! keeps the same file format. [`FileAccountStore`] is the owner-only JSON file
//! written atomically with `crate::secure::write_private`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::accounts::error::AccountsError;

/// The persisted bytes of an install's account store.
///
/// A composing host passes one to [`crate::accounts::AccountsConfig`]; a
/// missing store loads as `None` and becomes an empty one.
pub trait AccountStore: Send + Sync + fmt::Debug {
    fn location(&self) -> &Path;

    fn load(&self) -> Result<Option<Vec<u8>>, AccountsError>;

    fn save(&self, bytes: &[u8]) -> Result<(), AccountsError>;
}

/// The account store as one owner-only file.
#[derive(Debug, Clone)]
pub struct FileAccountStore {
    path: PathBuf,
}

impl FileAccountStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl AccountStore for FileAccountStore {
    fn location(&self) -> &Path {
        &self.path
    }

    fn load(&self) -> Result<Option<Vec<u8>>, AccountsError> {
        crate::secure::read_optional(&self.path).map_err(|source| AccountsError::StoreRead {
            path: self.path.clone(),
            source,
        })
    }

    fn save(&self, bytes: &[u8]) -> Result<(), AccountsError> {
        crate::secure::write_private(&self.path, bytes).map_err(|source| {
            AccountsError::StoreWrite {
                path: self.path.clone(),
                source,
            }
        })
    }
}
