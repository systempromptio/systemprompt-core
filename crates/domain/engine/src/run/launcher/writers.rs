//! The writer slot of a sandboxed run: no live writer, confined or not, shares
//! a directory tree with it.
//!
//! The launcher, outside every sandbox, takes the slot of the settled
//! workspace in the user's [`WriterRegistry`], the one the unconfined
//! engine's start path takes its writers' slots in too. The key is the
//! identity of the settled workspace directory (device, inode and path), never
//! anything read from inside it, and a slot collides with any live slot on an
//! ancestor or a descendant, so moving `.git`, writing a gitdir file or a
//! `commondir`, or naming a nested directory neither dodges a live writer nor
//! collides with another repository. The slot is an `flock` held by the
//! launcher process for the whole run, so it is released when that process
//! ends however it ends. The workspace is also marked as written by a
//! confined session, so host-side git over it later runs confined or is
//! refused. A second writer is refused with [`LaunchRefused::SecondWriter`]
//! before anything is launched.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use super::{LaunchRefused, Launcher, settle};
use crate::workspace::isolation::{RegistryError, RegistrySlot};

/// A held writer slot; dropping it releases the workspace.
#[derive(Debug)]
pub struct WriterSlot {
    slot: RegistrySlot,
}

impl WriterSlot {
    #[must_use]
    pub fn repository(&self) -> &Path {
        self.slot.root()
    }
}

impl Launcher {
    // Why: Takes the writer slot of the settled `workspace`, or refuses when a
    // live writer holds it, a directory above it or one inside it.
    pub fn take_writer(&self, workspace: &Path) -> Result<WriterSlot, LaunchRefused> {
        let settled = settle::workspace(workspace)?;
        match self.registry.take(settled.as_path(), true) {
            Ok(slot) => Ok(WriterSlot { slot }),
            Err(RegistryError::Held { root }) => {
                Err(LaunchRefused::SecondWriter { repository: root })
            },
            Err(RegistryError::Io(error)) => Err(LaunchRefused::Store(error)),
            Err(RegistryError::NoDataRoot) => Err(LaunchRefused::Store(std::io::Error::other(
                "this user has no data root for the writer registry",
            ))),
        }
    }
}
