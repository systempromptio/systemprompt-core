//! One lock of the writer registry: an `flock` on a file named for a key,
//! exclusive for the root a writer writes and shared for its ancestors.
//!
//! The file is removed only by a holder that has it exclusively, so after a
//! taker locks a file it checks the name still points at that same file and
//! retries when it does not: two takers never hold two different files of
//! one key.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use super::platform;

const ATTEMPTS: usize = 8;

// Why: A held lock; dropping it removes the file when no one else holds it.
#[derive(Debug)]
pub(super) struct Held {
    path: PathBuf,
    file: File,
}

// Why: Takes the lock named `key` under `dir`, or `None` when another
// holder's lock conflicts with it.
pub(super) fn take(dir: &Path, key: &str, exclusive: bool) -> io::Result<Option<Held>> {
    let path = dir.join(format!("{key}.lock"));
    for _ in 0..ATTEMPTS {
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        let locked = if exclusive {
            file.try_lock()
        } else {
            file.try_lock_shared()
        };
        match locked {
            Ok(()) => {},
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
        let named = match std::fs::metadata(&path) {
            Ok(meta) => Some(platform::identity(&meta)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        if named == Some(platform::identity(&file.metadata()?)) {
            return Ok(Some(Held { path, file }));
        }
    }
    Err(io::Error::other(format!(
        "the registry lock {} kept being replaced",
        path.display()
    )))
}

impl Drop for Held {
    fn drop(&mut self) {
        if self.file.try_lock().is_ok()
            && let Err(error) = std::fs::remove_file(&self.path)
        {
            tracing::debug!(error = %error, "a released registry lock file was kept");
        }
    }
}
