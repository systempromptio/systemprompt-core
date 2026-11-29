//! One sandbox policy, enforced by whichever backend the platform has.
//!
//! Widening is a pure function: it returns a new policy and leaves the old one
//! unchanged. A grant the policy already covers returns it unchanged; a grant
//! the ceiling does not cover is refused whatever a person approved. A write
//! grant lies under a `max_writable` root; a read grant lies inside the read
//! ceiling or under a `max_writable` root. A path with a `..` component is
//! never under anything, since it could leave a root while sharing its prefix.
//! The instance is on every preset's network allowlist, and the preset
//! pass-through variables carry no credential.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod presets;
mod session;

use std::path::{Component, Path};

use serde::{Deserialize, Serialize};
use systemprompt_models::sessions::{AbsolutePath, NetworkDestination, PathAccess, PolicyWidening};

pub use self::presets::{PACKAGE_REGISTRIES, SandboxPreset, package_registries};
pub use self::session::{SessionSandboxPolicy, WideningRefused, widening_request};

/// What a sandboxed session may read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "roots", rename_all = "snake_case")]
pub enum ReadScope {
    Everything,
    Roots(Vec<AbsolutePath>),
}

/// Where a sandboxed session may connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "destinations", rename_all = "snake_case")]
pub enum NetworkPolicy {
    None,
    Allowlist(Vec<NetworkDestination>),
}

/// Bounds on the processes a session starts. `None` leaves a bound to the
/// backend's own default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessLimits {
    pub processes: Option<u32>,
    pub memory_bytes: Option<u64>,
    pub cpu_seconds: Option<u64>,
}

/// Which environment variables pass into the sandbox. Anything not named is
/// filtered out.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentPolicy {
    pub pass_through: Vec<String>,
}

/// The one policy type every backend enforces.
///
/// Strength differs by backend;
/// the policy does not, and the conformance suite proves each backend
/// honours it. Widening adds one path or one destination for one session,
/// bounded by what the instance allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SandboxPolicy {
    pub writable_roots: Vec<AbsolutePath>,
    pub readable_roots: ReadScope,
    pub network: NetworkPolicy,
    pub process: ProcessLimits,
    pub environment: EnvironmentPolicy,
}

/// The most an instance lets any session's policy be widened to: the roots
/// a widening may write under, what it may read, and the destinations it may
/// reach.
///
/// Configured by the instance; a person approving a widening cannot
/// go past it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstanceSandboxCeiling {
    pub max_writable: Vec<AbsolutePath>,
    pub max_readable: ReadScope,
    pub destinations: Vec<NetworkDestination>,
}

/// A widening the instance's ceiling does not allow. Nothing was added.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the widening exceeds the instance's sandbox ceiling: {widening:?}")]
pub struct Exceeds {
    pub widening: PolicyWidening,
}

fn is_under(path: &Path, root: &Path) -> bool {
    !path.components().any(|c| c == Component::ParentDir) && path.starts_with(root)
}

fn covered(path: &Path, roots: &[AbsolutePath]) -> bool {
    roots.iter().any(|root| is_under(path, root.as_path()))
}

impl InstanceSandboxCeiling {
    /// Whether the ceiling allows one widening, whatever a person approved.
    pub fn admits(&self, widening: &PolicyWidening) -> Result<(), Exceeds> {
        let allowed = match widening {
            PolicyWidening::Path {
                path,
                access: PathAccess::Write,
            } => covered(path.as_path(), &self.max_writable),
            PolicyWidening::Path {
                path,
                access: PathAccess::Read,
            } => {
                covered(path.as_path(), &self.max_writable)
                    || match &self.max_readable {
                        ReadScope::Everything => !path
                            .as_path()
                            .components()
                            .any(|c| c == Component::ParentDir),
                        ReadScope::Roots(roots) => covered(path.as_path(), roots),
                    }
            },
            PolicyWidening::Destination(destination) => self.destinations.contains(destination),
        };
        if allowed {
            Ok(())
        } else {
            Err(Exceeds {
                widening: widening.clone(),
            })
        }
    }
}

impl SandboxPolicy {
    pub fn widen(
        &self,
        widening: &PolicyWidening,
        ceiling: &InstanceSandboxCeiling,
    ) -> Result<Self, Exceeds> {
        ceiling.admits(widening)?;
        let mut widened = self.clone();
        match widening {
            PolicyWidening::Path {
                path,
                access: PathAccess::Write,
            } => {
                if !covered(path.as_path(), &widened.writable_roots) {
                    widened.writable_roots.push(path.clone());
                }
            },
            PolicyWidening::Path {
                path,
                access: PathAccess::Read,
            } => {
                if let ReadScope::Roots(roots) = &mut widened.readable_roots
                    && !covered(path.as_path(), roots)
                    && !covered(path.as_path(), &self.writable_roots)
                {
                    roots.push(path.clone());
                }
            },
            PolicyWidening::Destination(destination) => match &mut widened.network {
                NetworkPolicy::None => {
                    widened.network = NetworkPolicy::Allowlist(vec![destination.clone()]);
                },
                NetworkPolicy::Allowlist(list) => {
                    if !list.contains(destination) {
                        list.push(destination.clone());
                    }
                },
            },
        }
        Ok(widened)
    }
}
