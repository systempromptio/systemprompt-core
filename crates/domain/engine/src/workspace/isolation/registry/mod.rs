//! The writer registry: one per user, shared by every process that writes in
//! a directory tree on this computer, confined or not.
//!
//! It lives in a lock directory under the user's platform data root
//! (`platform::data_root`), found from the operating system's user record,
//! not from anything a session sets, outside every workspace; the launcher
//! refuses any sandbox policy that reaches it. Both the unconfined engine's
//! start path and the sandboxed launcher take a slot here before a writer
//! starts.
//!
//! A slot is keyed by the identity of the settled root it writes: the device
//! and inode of that directory plus its settled path, never by anything read
//! from inside it (`.git`, a gitdir file, `commondir`), so a writer cannot
//! move its key by rearranging its own tree. Taking a slot takes an exclusive
//! lock on the root's key and a shared lock on the key of every ancestor, so
//! a root nested in another live writer's root, or one holding it, collides
//! however the trees are arranged, while disjoint roots do not. Each lock is
//! an `flock`, released by the kernel when its holder ends however it ends,
//! so a crashed holder's slot is free to the next taker; nothing expires by
//! time. A lock file is only ever removed while held exclusively, and a taker
//! checks the file it locked is still the one named, so a removal never
//! splits one key into two locks.
//!
//! A confined writer's root is also marked as having had one ([`marked`]).
//! The mark outlives the writer: host-side git over a repository a confined
//! session has written must run confined or be refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod lock;
mod platform;

use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use lock::Held;

const LOCKS: &str = "locks";
const CONFINED: &str = "confined";
const HEX: &[u8; 16] = b"0123456789abcdef";

/// Why a writer slot was not taken.
#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("another live writer holds {}", root.display())]
    Held { root: PathBuf },
    #[error("this user has no data root for the writer registry")]
    NoDataRoot,
    #[error("the writer registry could not be read or written")]
    Io(#[from] io::Error),
}

/// The registry at one directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriterRegistry {
    dir: PathBuf,
}

/// A held writer slot; dropping it releases the root.
#[derive(Debug)]
pub struct RegistrySlot {
    root: PathBuf,
    _locks: Vec<Held>,
}

impl RegistrySlot {
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    // Why: Whether this slot's root and `root` overlap, one holding the other.
    #[must_use]
    pub fn overlaps(&self, root: &Path) -> bool {
        root.starts_with(&self.root) || self.root.starts_with(root)
    }
}

impl WriterRegistry {
    // Why: The user's registry, under the platform data root of the user the
    // operating system says this process runs as.
    pub fn user() -> Result<Self, RegistryError> {
        let root = platform::data_root().ok_or(RegistryError::NoDataRoot)?;
        Self::at(&root.join("writers"))
    }

    // Why: A registry at `dir`, made owner-only when it does not exist.
    pub fn at(dir: &Path) -> Result<Self, RegistryError> {
        platform::private_dir(&dir.join(LOCKS))?;
        platform::private_dir(&dir.join(CONFINED))?;
        Ok(Self {
            dir: std::fs::canonicalize(dir)?,
        })
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    // Why: Takes the slot of `root` (settled here), refused with the root
    // that blocks it when a live writer holds it, an ancestor of it, or a
    // directory inside it. A `confined` writer also marks the root.
    pub fn take(&self, root: &Path, confined: bool) -> Result<RegistrySlot, RegistryError> {
        let root = std::fs::canonicalize(root)?;
        let locks = self.dir.join(LOCKS);
        let mut held = Vec::new();
        for (index, dir) in root.ancestors().enumerate() {
            let exclusive = index == 0;
            match lock::take(&locks, &key(dir)?, exclusive)? {
                Some(lock) => held.push(lock),
                None => {
                    return Err(RegistryError::Held {
                        root: dir.to_path_buf(),
                    });
                },
            }
        }
        if confined {
            let mark = self.dir.join(CONFINED).join(key(&root)?);
            std::fs::write(mark, root.as_os_str().as_encoded_bytes())?;
        }
        Ok(RegistrySlot { root, _locks: held })
    }

    // Why: A root a confined writer has written that overlaps `repository`,
    // if any. A mark whose root no longer has the identity it was made for is
    // removed instead.
    #[must_use]
    pub fn marked(&self, repository: &Path) -> Option<PathBuf> {
        let repository = std::fs::canonicalize(repository).ok()?;
        let entries = std::fs::read_dir(self.dir.join(CONFINED)).ok()?;
        for entry in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let root = PathBuf::from(text);
            // Why: discard-ok: a root that no longer resolves has lost its mark's identity
            let current = key(&root).ok();
            if current.as_deref() != entry.file_name().to_str() {
                if let Err(error) = std::fs::remove_file(entry.path()) {
                    tracing::debug!(error = %error, "a stale confined-writer mark was kept");
                }
                continue;
            }
            if root.starts_with(&repository) || repository.starts_with(&root) {
                return Some(root);
            }
        }
        None
    }
}

// Why: The key of a directory: its device, inode and path, hashed.
fn key(dir: &Path) -> io::Result<String> {
    let (device, inode) = platform::identity(&std::fs::metadata(dir)?);
    let mut hasher = Sha256::new();
    hasher.update(format!("{device}:{inode}:").as_bytes());
    hasher.update(dir.as_os_str().as_encoded_bytes());
    let mut name = String::with_capacity(64);
    for byte in hasher.finalize() {
        name.push(char::from(HEX[usize::from(byte >> 4)]));
        name.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    Ok(name)
}
