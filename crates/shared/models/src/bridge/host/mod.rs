//! Host identity: the bridge-owned hosts core writes configuration for, and
//! the catalog an instance or a device composition serves.
//!
//! A host is named by a [`HostId`] (the kebab id every config file, header
//! and loopback token scope carries) and described by a [`HostDescriptor`].
//! [`HostKind`] is the closed set of the seven hosts the bridge enrols and
//! configures, because the bridge writes those products' config files;
//! [`HostCatalog::bridge_hosts`] holds their descriptors. A host that reads
//! and verifies the signed manifest itself ([`ConfigOwner::Host`]) is never
//! named in code: whoever composes it adds its descriptor with
//! [`HostCatalog::with`].
//!
//! A host is one packaging of one product: Codex ships as a desktop app
//! (`codex`) and a CLI (`codex-cli`), `OpenCode` likewise (`opencode`,
//! `opencode-cli`). Both packagings of a product read one configuration tree,
//! so "same product, different packaging" is the typed relation
//! [`HostKind::product`] / [`HostKind::kind`], never a prefix test on the id.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod catalog;

pub use catalog::{HookFamily, HostCatalog, HostCatalogError, HostDescriptor, InstanceHosts};

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{HostId, HostProductId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostKind {
    ClaudeCode,
    ClaudeDesktop,
    Codex,
    CodexCli,
    #[serde(rename = "opencode")]
    OpenCode,
    #[serde(rename = "opencode-cli")]
    OpenCodeCli,
    Hermes,
}

/// How a host is packaged.
///
/// A desktop application has a bundle or installer the bridge can locate and
/// launch; a command-line tool is found on `PATH`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostAppKind {
    DesktopApp,
    CliTool,
}

/// Who writes a host's configuration and holds its loopback credential.
///
/// The bridge enrols, syncs and mints a loopback credential for a
/// [`ConfigOwner::Bridge`] host. A [`ConfigOwner::Host`] host reads and
/// verifies the signed manifest itself: the bridge writes it no profile,
/// lists it nowhere and issues it no credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConfigOwner {
    Bridge,
    Host,
}

/// The product behind one or more [`HostKind`] packagings.
///
/// Every packaging of a product reads the same configuration tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostProduct {
    Claude,
    Codex,
    OpenCode,
    Hermes,
}

impl HostKind {
    pub const ALL: [Self; 7] = [
        Self::ClaudeCode,
        Self::ClaudeDesktop,
        Self::Codex,
        Self::CodexCli,
        Self::OpenCode,
        Self::OpenCodeCli,
        Self::Hermes,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::ClaudeDesktop => "claude-desktop",
            Self::Codex => "codex",
            Self::CodexCli => "codex-cli",
            Self::OpenCode => "opencode",
            Self::OpenCodeCli => "opencode-cli",
            Self::Hermes => "hermes",
        }
    }

    #[must_use]
    pub fn id(self) -> HostId {
        HostId::new(self.as_str())
    }

    #[must_use]
    pub fn from_id(id: &HostId) -> Option<Self> {
        id.as_str().parse().ok()
    }

    #[must_use]
    pub const fn kind(self) -> HostAppKind {
        match self {
            Self::ClaudeDesktop | Self::Codex | Self::OpenCode => HostAppKind::DesktopApp,
            Self::ClaudeCode | Self::CodexCli | Self::OpenCodeCli | Self::Hermes => {
                HostAppKind::CliTool
            },
        }
    }

    #[must_use]
    pub const fn product(self) -> HostProduct {
        match self {
            Self::ClaudeCode | Self::ClaudeDesktop => HostProduct::Claude,
            Self::Codex | Self::CodexCli => HostProduct::Codex,
            Self::OpenCode | Self::OpenCodeCli => HostProduct::OpenCode,
            Self::Hermes => HostProduct::Hermes,
        }
    }

    #[must_use]
    pub const fn config_owner(self) -> ConfigOwner {
        ConfigOwner::Bridge
    }

    #[must_use]
    pub const fn hook_family(self) -> HookFamily {
        match self.product() {
            HostProduct::OpenCode => HookFamily::OpenCodePlugin,
            HostProduct::Claude | HostProduct::Codex | HostProduct::Hermes => {
                HookFamily::ClaudeHooks
            },
        }
    }

    #[must_use]
    pub fn descriptor(self) -> HostDescriptor {
        HostDescriptor {
            id: self.id(),
            product: HostProductId::new(self.product().as_str()),
            app_kind: self.kind(),
            config_owner: self.config_owner(),
            min_bridge_version: None,
            hook_family: self.hook_family(),
        }
    }

    // Why: Claude Code and Claude Desktop are one product but keep separate
    // configuration (managed settings file versus policy hive), so only the
    // Codex and OpenCode pairs share a written config tree.
    #[must_use]
    pub const fn shares_config_with(self) -> Option<Self> {
        match self {
            Self::Codex => Some(Self::CodexCli),
            Self::CodexCli => Some(Self::Codex),
            Self::OpenCode => Some(Self::OpenCodeCli),
            Self::OpenCodeCli => Some(Self::OpenCode),
            Self::ClaudeCode | Self::ClaudeDesktop | Self::Hermes => None,
        }
    }

    pub fn parse_list<S: AsRef<str>>(hosts: &[S]) -> Result<Vec<Self>, UnknownHostKind> {
        hosts.iter().map(|host| host.as_ref().parse()).collect()
    }

    pub fn validate_targets<S: AsRef<str>>(hosts: &[S]) -> Result<(), UnknownHostKind> {
        hosts
            .iter()
            .map(S::as_ref)
            .filter(|host| *host != COWORK_TARGET)
            .try_for_each(|host| {
                if HostId::try_new(host).is_ok() {
                    Ok(())
                } else {
                    Err(UnknownHostKind(host.to_owned()))
                }
            })
    }
}

// Why: Cowork is not a host; it receives the Claude Desktop plugin bundle,
// so a `hosts:` list may name it beside the host ids.
pub const COWORK_TARGET: &str = "cowork";

impl HostProduct {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::OpenCode => "opencode",
            Self::Hermes => "hermes",
        }
    }

    #[must_use]
    pub fn targeted_by<S: AsRef<str>>(self, hosts: &[S]) -> bool {
        hosts.iter().any(|host| {
            host.as_ref()
                .parse::<HostKind>()
                .is_ok_and(|kind| kind.product() == self)
        })
    }

    pub fn hosts(self) -> impl Iterator<Item = HostKind> {
        HostKind::ALL
            .into_iter()
            .filter(move |host| host.product() == self)
    }
}

impl fmt::Display for HostKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Display for HostAppKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::DesktopApp => "desktop-app",
            Self::CliTool => "cli-tool",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown host id `{0}`")]
pub struct UnknownHostKind(pub String);

impl FromStr for HostKind {
    type Err = UnknownHostKind;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == s)
            .ok_or_else(|| UnknownHostKind(s.to_owned()))
    }
}
