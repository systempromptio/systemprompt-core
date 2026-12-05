//! Host descriptors, the catalog a composition serves, and the hosts an
//! instance serves.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet};

use systemprompt_identifiers::{HostId, HostProductId};

use super::{COWORK_TARGET, ConfigOwner, HostAppKind, HostKind, UnknownHostKind};
use crate::feedback::EvaluatorClient;
use crate::mcp::ExecutionSource;
use crate::origin::ClientKind;

/// The hook wire protocol a host's tool-completion hook speaks.
///
/// `ClaudeHooks` and `OpenCodePlugin` are the two hook protocols core
/// implements for bridge-owned hosts; `HostOwned` is a host that reports its
/// own hook under its host id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HookFamily {
    ClaudeHooks,
    OpenCodePlugin,
    HostOwned,
}

/// How a host lays out the `SKILL.md` of an installed skill.
///
/// `Claude` names the skill by its key in kebab case and carries the authored
/// pass-through frontmatter; `KebabName` names it by its key reduced to a
/// kebab-case directory name; `AuthoredName` names it by its authored name.
/// The two others carry `name` and `description` alone.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SkillLayout {
    #[default]
    Claude,
    KebabName,
    AuthoredName,
}

/// Everything core needs to know about one host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostDescriptor {
    pub id: HostId,
    pub product: HostProductId,
    pub app_kind: HostAppKind,
    pub config_owner: ConfigOwner,
    pub min_bridge_version: Option<semver::Version>,
    pub hook_family: HookFamily,
    pub skill_layout: SkillLayout,
}

/// The hosts one composition knows, keyed by id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostCatalog(BTreeMap<HostId, HostDescriptor>);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HostCatalogError {
    #[error("host {0} declared twice")]
    Duplicate(HostId),
    #[error(
        "host id {0} is reserved: it names a non-host client, an execution source or a bridge product"
    )]
    Reserved(HostId),
}

const RESERVED_SOURCES: [ExecutionSource; 3] = [
    ExecutionSource::InProcess,
    ExecutionSource::Proxy,
    ExecutionSource::Gateway,
];

impl HostCatalog {
    #[must_use]
    pub fn bridge_hosts() -> Self {
        Self(
            HostKind::ALL
                .into_iter()
                .map(|kind| (kind.id(), kind.descriptor()))
                .collect(),
        )
    }

    #[must_use]
    pub fn is_reserved(id: &HostId) -> bool {
        let word = id.as_str();
        word == COWORK_TARGET
            || ClientKind::FIXED
                .iter()
                .any(|kind| kind.product().is_none() && kind.as_str() == word)
            || RESERVED_SOURCES
                .iter()
                .any(|source| source.as_str() == word)
            || (HostKind::from_id(id).is_none()
                && EvaluatorClient::ALL
                    .iter()
                    .any(|client| client.wire_name() == word))
    }

    pub fn with(mut self, descriptor: HostDescriptor) -> Result<Self, HostCatalogError> {
        if Self::is_reserved(&descriptor.id) {
            return Err(HostCatalogError::Reserved(descriptor.id));
        }
        if self.0.contains_key(&descriptor.id) {
            return Err(HostCatalogError::Duplicate(descriptor.id));
        }
        self.0.insert(descriptor.id.clone(), descriptor);
        Ok(self)
    }

    #[must_use]
    pub fn get(&self, id: &HostId) -> Option<&HostDescriptor> {
        self.0.get(id)
    }

    #[must_use]
    pub fn contains(&self, id: &HostId) -> bool {
        self.0.contains_key(id)
    }

    #[must_use]
    pub fn config_owner(&self, id: &HostId) -> Option<ConfigOwner> {
        self.get(id).map(|descriptor| descriptor.config_owner)
    }

    #[must_use]
    pub fn shares_config_with(&self, id: &HostId) -> Option<&HostId> {
        let sibling = HostKind::from_id(id)?.shares_config_with()?.id();
        self.0.get_key_value(&sibling).map(|(key, _)| key)
    }

    pub fn iter(&self) -> impl Iterator<Item = &HostDescriptor> {
        self.0.values()
    }

    pub fn validate_targets<S: AsRef<str>>(&self, hosts: &[S]) -> Result<(), UnknownHostKind> {
        hosts
            .iter()
            .map(S::as_ref)
            .filter(|host| *host != COWORK_TARGET)
            .try_for_each(|host| match HostId::try_new(host) {
                Ok(id) if self.contains(&id) => Ok(()),
                _ => Err(UnknownHostKind(host.to_owned())),
            })
    }
}

/// The hosts an instance serves, and the opt-in subset that reaches only the
/// users who turn it on.
///
/// A served host whose descriptor names [`ConfigOwner::Host`] also reaches
/// only the users who turn it on, whether or not `opt_in` names it: the
/// "served to every user by default" rule is about the hosts the bridge
/// configures. A host absent from `catalog` is treated as one that
/// configures itself, so it is never a default host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstanceHosts {
    pub enabled: Vec<HostId>,
    pub opt_in: BTreeSet<HostId>,
    pub catalog: HostCatalog,
}

impl InstanceHosts {
    #[must_use]
    pub fn serves(&self, host: &HostId) -> bool {
        self.enabled.contains(host)
    }

    #[must_use]
    pub fn is_opt_in(&self, host: &HostId) -> bool {
        self.opt_in.contains(host)
    }

    #[must_use]
    pub fn configures_itself(&self, host: &HostId) -> bool {
        self.catalog.config_owner(host) != Some(ConfigOwner::Bridge)
    }

    #[must_use]
    pub fn enabled_by_own_row(&self, host: &HostId) -> bool {
        self.configures_itself(host) || self.is_opt_in(host)
    }

    pub fn by_default(&self) -> impl Iterator<Item = &HostId> + '_ {
        self.enabled
            .iter()
            .filter(|host| !self.enabled_by_own_row(host))
    }
}
