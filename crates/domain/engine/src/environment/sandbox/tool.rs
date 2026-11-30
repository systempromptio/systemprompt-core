//! Host-side tools confined to the programs they are made of.
//!
//! [`launch_tool`] starts a program that may execute only the files and
//! directories its [`ToolConfinement`] names as executable: nothing under a
//! repository, a workspace, HOME or any root a session can write runs, even
//! if the program is told to run it after it started. It has no network and
//! no unix-domain socket, reads the system's library and data directories
//! and the named roots, and writes only the named writable roots. Where the
//! backend is missing ([`tool_confinement_available`] is false) the launch
//! is refused with [`ModeUnavailable::NoSandboxBackend`]; the caller decides
//! whether it may run the tool unconfined instead, and nothing here does.
//!
//! [`forbid_inspection`] makes this process non-dumpable, so no other
//! process of the same user opens its memory or environment through
//! `/proc`; a process calls it before it holds a secret.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use systemprompt_models::sessions::ModeUnavailable;
use tokio::process::Child;

use super::platform;
use crate::environment::contract::ProcessSpec;
use crate::environment::error::EnvironmentError;

/// What a confined host-side tool may reach.
///
/// Every path must be absolute and name itself as it resolves: a symlink
/// anywhere on it fails the launch. `removable` are directories whose entries
/// may be removed, for a tool that deletes a directory it was given as
/// writable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolConfinement {
    pub executable: Vec<PathBuf>,
    pub readable: Vec<PathBuf>,
    pub writable: Vec<PathBuf>,
    pub removable: Vec<PathBuf>,
}

#[must_use]
pub fn tool_confinement_available() -> bool {
    platform::tool_available()
}

pub fn launch_tool(
    confinement: &ToolConfinement,
    spec: &ProcessSpec,
) -> Result<Child, EnvironmentError> {
    if !platform::tool_available() {
        return Err(EnvironmentError::Unavailable(
            ModeUnavailable::NoSandboxBackend,
        ));
    }
    platform::launch_tool(confinement, spec)
}

pub fn forbid_inspection() -> std::io::Result<()> {
    platform::forbid_inspection()
}
