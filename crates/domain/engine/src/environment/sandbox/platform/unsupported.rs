//! Systems without a sandbox backend: `Sandboxed` is refused here with its
//! reason, nothing presents itself as confined, and nothing is enforced.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io;
use std::path::{Path, PathBuf};

use tokio::process::Child;

use systemprompt_models::sessions::ModeUnavailable;

use super::ConfinedProcess;
use crate::environment::contract::ProcessSpec;
use crate::environment::error::EnvironmentError;
use crate::environment::policy::{ProcessLimits, SandboxPolicy};
use crate::environment::sandbox::verified::Unverified;
use crate::environment::sandbox::{Enforcement, ToolConfinement};

/// No cgroup leaf exists off Linux; none is ever made.
#[derive(Debug, Clone, Copy)]
pub enum CgroupLeaf {}

impl CgroupLeaf {
    #[must_use]
    pub const fn path(&self) -> &Path {
        match *self {}
    }
}

pub(in crate::environment::sandbox) const fn probe() -> Result<(), ModeUnavailable> {
    Err(ModeUnavailable::NoSandboxBackend)
}

#[must_use]
pub const fn enforcement(_cgroup_parent: Option<&Path>) -> Enforcement {
    Enforcement {
        enforced: Vec::new(),
    }
}

pub const fn cgroup_leaf(
    _parent: &Path,
    _name: &str,
    _limits: ProcessLimits,
) -> Result<CgroupLeaf, EnvironmentError> {
    Err(EnvironmentError::Unavailable(
        ModeUnavailable::NoSandboxBackend,
    ))
}

pub const fn remove_cgroup_leaf(_parent: &Path, _name: &str) -> io::Result<bool> {
    Ok(false)
}

pub(in crate::environment::sandbox) const fn is_confined() -> bool {
    false
}

pub(in crate::environment::sandbox) const fn verify(
    _writable: &[PathBuf],
) -> Result<(), Unverified> {
    Err(Unverified::NoBackend)
}

pub(in crate::environment::sandbox) const fn launch(
    _policy: &SandboxPolicy,
    _spec: &ProcessSpec,
    _leaf: Option<&CgroupLeaf>,
) -> Result<ConfinedProcess, EnvironmentError> {
    Err(EnvironmentError::Unavailable(
        ModeUnavailable::NoSandboxBackend,
    ))
}

#[must_use]
pub const fn tool_available() -> bool {
    false
}

pub const fn launch_tool(
    _confinement: &ToolConfinement,
    _spec: &ProcessSpec,
) -> Result<Child, EnvironmentError> {
    Err(EnvironmentError::Unavailable(
        ModeUnavailable::NoSandboxBackend,
    ))
}

// Why: No system here offers a non-dumpable flag through this backend; no
// confined tool runs here either, so there is no tool to keep out.
pub const fn forbid_inspection() -> io::Result<()> {
    Ok(())
}
