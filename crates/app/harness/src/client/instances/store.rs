//! Where an install keeps its instance ledger, and the handle that saves it
//! after every change.
//!
//! [`FileLedgerStore`] keeps it as one owner-only JSON file written
//! atomically, beside the account store; a file that does not decode or names
//! a newer version is reported and left as it is.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use systemprompt_device::secure::{SecureError, read_optional, write_private};

use super::ledger::{InstanceLedger, LEDGER_VERSION};

/// Why the ledger could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum LedgerStoreError {
    #[error("reading the instance ledger {path}")]
    Read { path: PathBuf, source: SecureError },
    #[error("the instance ledger {path} does not decode")]
    Corrupt {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("the instance ledger {path} names version {found}, newer than this build reads")]
    Version { path: PathBuf, found: u32 },
    #[error("encoding the instance ledger")]
    Encode(#[source] serde_json::Error),
    #[error("writing the instance ledger {path}")]
    Write { path: PathBuf, source: SecureError },
}

/// Where an install keeps its instance ledger.
pub trait LedgerStore: Send + Sync + fmt::Debug {
    fn load(&self) -> Result<Option<InstanceLedger>, LedgerStoreError>;
    fn save(&self, ledger: &InstanceLedger) -> Result<(), LedgerStoreError>;
}

/// A ledger held in memory: tests, and an install that keeps nothing.
#[derive(Debug, Default)]
pub struct MemoryLedgerStore {
    saved: Mutex<Option<InstanceLedger>>,
}

impl MemoryLedgerStore {
    #[must_use]
    pub fn saved(&self) -> Option<InstanceLedger> {
        self.saved.lock().clone()
    }
}

impl LedgerStore for MemoryLedgerStore {
    fn load(&self) -> Result<Option<InstanceLedger>, LedgerStoreError> {
        Ok(self.saved.lock().clone())
    }

    fn save(&self, ledger: &InstanceLedger) -> Result<(), LedgerStoreError> {
        *self.saved.lock() = Some(ledger.clone());
        Ok(())
    }
}

/// A ledger kept as one owner-only JSON file.
#[derive(Debug, Clone)]
pub struct FileLedgerStore {
    path: PathBuf,
}

impl FileLedgerStore {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl LedgerStore for FileLedgerStore {
    fn load(&self) -> Result<Option<InstanceLedger>, LedgerStoreError> {
        let path = self.path.clone();
        let Some(bytes) = read_optional(&self.path).map_err(|source| LedgerStoreError::Read {
            path: path.clone(),
            source,
        })?
        else {
            return Ok(None);
        };
        let ledger: InstanceLedger =
            serde_json::from_slice(&bytes).map_err(|source| LedgerStoreError::Corrupt {
                path: path.clone(),
                source,
            })?;
        if ledger.version > LEDGER_VERSION {
            return Err(LedgerStoreError::Version {
                path,
                found: ledger.version,
            });
        }
        Ok(Some(ledger))
    }

    fn save(&self, ledger: &InstanceLedger) -> Result<(), LedgerStoreError> {
        let mut bytes = serde_json::to_vec_pretty(ledger).map_err(LedgerStoreError::Encode)?;
        bytes.push(b'\n');
        write_private(&self.path, &bytes).map_err(|source| LedgerStoreError::Write {
            path: self.path.clone(),
            source,
        })
    }
}

/// The ledger of this install, saved through its store after every change.
#[derive(Clone)]
pub struct InstanceBook {
    ledger: Arc<Mutex<InstanceLedger>>,
    store: Arc<dyn LedgerStore>,
}

impl fmt::Debug for InstanceBook {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InstanceBook")
            .field("ledger", &*self.ledger.lock())
            .finish_non_exhaustive()
    }
}

impl InstanceBook {
    pub fn open(store: Arc<dyn LedgerStore>) -> Result<Self, LedgerStoreError> {
        let mut ledger = store.load()?.unwrap_or_default();
        ledger.version = LEDGER_VERSION;
        Ok(Self {
            ledger: Arc::new(Mutex::new(ledger)),
            store,
        })
    }

    #[must_use]
    pub fn ledger(&self) -> InstanceLedger {
        self.ledger.lock().clone()
    }

    pub fn edit<T>(
        &self,
        change: impl FnOnce(&mut InstanceLedger) -> T,
    ) -> Result<T, LedgerStoreError> {
        let mut guard = self.ledger.lock();
        let mut next = guard.clone();
        let answer = change(&mut next);
        if next != *guard {
            self.store.save(&next)?;
            *guard = next;
        }
        drop(guard);
        Ok(answer)
    }
}
