//! The process holding a session's writer slot.
//!
//! Every engine takes a lock file of its own under its data directory for as
//! long as it lives, and a session's writer slot names that file by its
//! absolute path, so an engine over the same store with another data
//! directory can still tell whether the holder lives. A slot
//! whose file is no longer locked was left by a process that stopped, so the
//! second-writer rule does not count it and start-up reconciliation releases
//! it. A slot naming no holder, or one whose file cannot be checked, is
//! counted: an unknown holder is taken to be alive.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const HOLDERS: &str = "holders";
const SUFFIX: &str = ".lock";

#[derive(Debug)]
pub(crate) struct Holder {
    token: String,
    _lock: File,
}

impl Holder {
    pub(crate) fn acquire(data: &Path) -> io::Result<Self> {
        let dir = data.join(HOLDERS);
        std::fs::create_dir_all(&dir)?;
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let path = dir.join(format!("{}-{nanos}{SUFFIX}", std::process::id()));
        let lock = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let token = path
            .canonicalize()?
            .into_os_string()
            .into_string()
            .map_err(|_unicode| io::Error::from(io::ErrorKind::InvalidData))?;
        lock.try_lock().map_err(|error| match error {
            TryLockError::Error(error) => error,
            TryLockError::WouldBlock => io::Error::from(io::ErrorKind::WouldBlock),
        })?;
        Ok(Self { token, _lock: lock })
    }

    pub(crate) fn token(&self) -> &str {
        &self.token
    }
}

fn lock_file(token: &str) -> Option<&Path> {
    let path = Path::new(token);
    let named = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(SUFFIX));
    let under = path
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|parent| parent == HOLDERS);
    (path.is_absolute() && named && under).then_some(path)
}

pub(crate) fn alive(token: &str) -> bool {
    let Some(path) = lock_file(token) else {
        return true;
    };
    match File::open(path) {
        Err(error) => error.kind() != io::ErrorKind::NotFound,
        Ok(file) => match file.try_lock() {
            Ok(()) => false,
            Err(TryLockError::WouldBlock | TryLockError::Error(_)) => true,
        },
    }
}
