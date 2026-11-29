//! The common starting policies, and the one list of package registries the
//! registries preset admits.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_models::sessions::{AbsolutePath, NetworkDestination};

use super::{EnvironmentPolicy, NetworkPolicy, ProcessLimits, ReadScope, SandboxPolicy};

/// The common starting policies. Each writes only to the workspace and can
/// always reach the instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SandboxPreset {
    Workspace,
    WorkspaceWithRegistries,
}

impl SandboxPreset {
    pub const ALL: [Self; 2] = [Self::Workspace, Self::WorkspaceWithRegistries];
}

/// The hosts of the common package registries, all reached over TLS on 443.
pub const PACKAGE_REGISTRIES: [&str; 9] = [
    "registry.npmjs.org",
    "registry.yarnpkg.com",
    "pypi.org",
    "files.pythonhosted.org",
    "crates.io",
    "index.crates.io",
    "static.crates.io",
    "proxy.golang.org",
    "repo.maven.apache.org",
];

const REGISTRY_PORT: u16 = 443;

const BASE_ENVIRONMENT: [&str; 6] = ["PATH", "HOME", "LANG", "LC_ALL", "TERM", "TMPDIR"];

/// [`PACKAGE_REGISTRIES`] as network destinations.
#[must_use]
pub fn package_registries() -> Vec<NetworkDestination> {
    PACKAGE_REGISTRIES
        .iter()
        .map(|host| NetworkDestination {
            host: (*host).to_owned(),
            port: REGISTRY_PORT,
        })
        .collect()
}

impl SandboxPolicy {
    #[must_use]
    pub fn preset(
        preset: SandboxPreset,
        workspace: AbsolutePath,
        instance: NetworkDestination,
    ) -> Self {
        let mut destinations = vec![instance];
        if preset == SandboxPreset::WorkspaceWithRegistries {
            destinations.extend(package_registries());
        }
        Self {
            writable_roots: vec![workspace],
            readable_roots: ReadScope::Everything,
            network: NetworkPolicy::Allowlist(destinations),
            process: ProcessLimits::default(),
            environment: EnvironmentPolicy {
                pass_through: BASE_ENVIRONMENT
                    .iter()
                    .map(|name| (*name).to_owned())
                    .collect(),
            },
        }
    }
}
