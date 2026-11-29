//! Systems without a sandbox backend: `Sandboxed` is refused here with its
//! reason, nothing presents itself as confined, and nothing is enforced.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_models::sessions::ModeUnavailable;

use super::ConfinedProcess;
use crate::environment::contract::ProcessSpec;
use crate::environment::error::EnvironmentError;
use crate::environment::policy::{ProcessLimits, SandboxPolicy};
use crate::environment::sandbox::Guarantee;
use crate::environment::sandbox::verified::Unverified;

/// No cgroup leaf exists off Linux; none is ever made.
#[derive(Debug)]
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

pub(in crate::environment::sandbox) const fn guarantees(
    _cgroup_parent: Option<&Path>,
) -> Vec<Guarantee> {
    Vec::new()
}

pub(in crate::environment::sandbox) const fn cgroup_leaf(
    _parent: &Path,
    _name: &str,
    _limits: ProcessLimits,
) -> Result<CgroupLeaf, EnvironmentError> {
    Err(EnvironmentError::Unavailable(
        ModeUnavailable::NoSandboxBackend,
    ))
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
