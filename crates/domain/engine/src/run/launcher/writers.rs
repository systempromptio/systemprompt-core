//! The writer slot of a sandboxed run: one live sandboxed run writes in a
//! repository at a time.
//!
//! The launcher, outside every sandbox, keys a repository by its canonical
//! common git directory, found by reading the `.git` entries above the
//! workspace (no git runs), or by the settled workspace when there is none.
//! The slot is an exclusive lock on a file named for that key in the
//! launcher's store, held by the launcher process for the whole run, so it
//! is released when that process ends however it ends. A second run over the
//! same repository and data root is refused with
//! [`LaunchRefused::SecondWriter`] before anything is launched.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::{LaunchRefused, Launcher, settle};

const WRITERS: &str = "writers";
const GITDIR: &str = "gitdir:";
const HEX: &[u8; 16] = b"0123456789abcdef";

/// A held writer slot; dropping it releases the repository.
#[derive(Debug)]
pub struct WriterSlot {
    repository: PathBuf,
    _lock: File,
}

impl WriterSlot {
    #[must_use]
    pub fn repository(&self) -> &Path {
        &self.repository
    }
}

impl Launcher {
    // Why: Takes the writer slot of the repository `workspace` lies in, or
    // refuses when another live run holds it.
    pub fn take_writer(&self, workspace: &Path) -> Result<WriterSlot, LaunchRefused> {
        let settled = settle::workspace(workspace)?;
        let repository = repository(settled.as_path());
        let dir = self.dir().join(WRITERS);
        std::fs::create_dir_all(&dir).map_err(LaunchRefused::Store)?;
        let digest = Sha256::digest(repository.as_os_str().as_encoded_bytes());
        let mut name = String::with_capacity(digest.len() * 2 + 5);
        for byte in digest {
            name.push(char::from(HEX[usize::from(byte >> 4)]));
            name.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        name.push_str(".lock");
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join(name))
            .map_err(LaunchRefused::Store)?;
        match lock.try_lock() {
            Ok(()) => Ok(WriterSlot {
                repository,
                _lock: lock,
            }),
            Err(TryLockError::WouldBlock) => Err(LaunchRefused::SecondWriter { repository }),
            Err(TryLockError::Error(error)) => Err(LaunchRefused::Store(error)),
        }
    }
}

// Why: The canonical common git directory of the nearest repository above
// `settled`: a `.git` directory, or the directory a `.git` file names and
// its `commondir` when it is a linked working copy. The settled workspace
// when there is none.
fn repository(settled: &Path) -> PathBuf {
    for dir in settled.ancestors() {
        let dot = dir.join(".git");
        let Ok(meta) = std::fs::symlink_metadata(&dot) else {
            continue;
        };
        let git = if meta.is_dir() {
            dot
        } else {
            let Some(named) = std::fs::read_to_string(&dot).ok().and_then(|text| {
                text.trim()
                    .strip_prefix(GITDIR)
                    .map(str::trim)
                    .map(PathBuf::from)
            }) else {
                continue;
            };
            let named = dir.join(named);
            match std::fs::read_to_string(named.join("commondir")) {
                Ok(common) => named.join(common.trim()),
                Err(_) => named,
            }
        };
        return std::fs::canonicalize(&git).unwrap_or(git);
    }
    settled.to_path_buf()
}
