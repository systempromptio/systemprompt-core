//! Marketplace membership selection over a resolved [`ServicesConfig`].
//!
//! Resolves which enabled plugins a marketplace carries and which skills those
//! plugins (and the agents they select) contribute, and which hosts the
//! instance serves.
//!
//! A host the bridge configures is served unless its `external_agents` entry
//! says `enabled: false`. A host that configures itself exists only through
//! an entry carrying `host_owned`, and is served only while that entry says
//! `enabled: true`. [`ServicesConfig::host_catalog`] is the bridge hosts plus
//! every declared host that configures itself.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet};

use super::external_agent::external_agent_host;
use super::{ExternalAgentConfig, MarketplaceConfig, PluginConfig, ServicesConfig};
use systemprompt_identifiers::HostId;
use systemprompt_models::bridge::host::{HostCatalog, HostKind, InstanceHosts};
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::plugin::ComponentSource;

impl ServicesConfig {
    fn external_agent(&self, host: &HostId) -> Option<&ExternalAgentConfig> {
        self.external_agents
            .iter()
            .find(|(key, _)| external_agent_host(key).as_ref() == Some(host))
            .map(|(_, agent)| agent)
    }

    fn host_owned_agents(&self) -> Vec<(HostId, &ExternalAgentConfig)> {
        let mut declared: Vec<(HostId, &ExternalAgentConfig)> = self
            .external_agents
            .iter()
            .filter(|(_, agent)| agent.host_owned.is_some())
            .filter_map(|(key, agent)| external_agent_host(key).map(|host| (host, agent)))
            .collect();
        declared.sort_by(|a, b| a.0.cmp(&b.0));
        declared
    }

    #[must_use]
    pub fn host_catalog(&self) -> HostCatalog {
        let mut catalog = HostCatalog::bridge_hosts();
        for (host, agent) in self.host_owned_agents() {
            let Some(descriptor) = agent.host_descriptor(&host) else {
                continue;
            };
            catalog = match catalog.clone().with(descriptor) {
                Ok(next) => next,
                Err(error) => {
                    tracing::warn!(%error, "external agent declares a host already in the catalog; skipped");
                    catalog
                },
            };
        }
        catalog
    }

    #[must_use]
    pub fn instance_enabled_hosts(&self) -> Vec<HostId> {
        let bridge = HostKind::ALL
            .into_iter()
            .map(HostKind::id)
            .filter(|host| self.external_agent(host).is_none_or(|agent| agent.enabled));
        let host_owned = self
            .host_owned_agents()
            .into_iter()
            .filter(|(_, agent)| agent.enabled)
            .map(|(host, _)| host);
        bridge.chain(host_owned).collect()
    }

    #[must_use]
    pub fn declared_host_owned(&self) -> Vec<HostId> {
        self.host_owned_agents()
            .into_iter()
            .map(|(host, _)| host)
            .collect()
    }

    #[must_use]
    pub fn instance_hosts(&self) -> InstanceHosts {
        let enabled = self.instance_enabled_hosts();
        let opt_in = enabled
            .iter()
            .filter(|host| {
                self.external_agent(host)
                    .is_some_and(|agent| !agent.default_enabled)
            })
            .cloned()
            .collect();
        InstanceHosts {
            enabled,
            opt_in,
            catalog: self.host_catalog(),
        }
    }

    #[must_use]
    pub fn instance_host_extensions(&self) -> BTreeMap<HostId, Vec<HostExtensionId>> {
        self.host_owned_agents()
            .into_iter()
            .filter(|(_, agent)| agent.enabled && !agent.extensions.is_empty())
            .map(|(host, agent)| (host, agent.extensions.clone()))
            .collect()
    }

    #[must_use]
    pub fn enabled_marketplaces(&self) -> Vec<&MarketplaceConfig> {
        let mut out: Vec<&MarketplaceConfig> =
            self.marketplaces.values().filter(|m| m.enabled).collect();
        out.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
        out
    }

    #[must_use]
    pub fn marketplace_plugin_configs(
        &self,
        marketplace: &MarketplaceConfig,
    ) -> Vec<&PluginConfig> {
        let mut out: Vec<&PluginConfig> = self
            .plugins
            .values()
            .filter(|p| p.enabled)
            .filter(|p| {
                marketplace.plugins.include.is_empty()
                    || marketplace
                        .plugins
                        .include
                        .iter()
                        .any(|inc| inc == p.id.as_str())
            })
            .collect();
        out.sort_by(|a, b| a.id.as_str().cmp(b.id.as_str()));
        out
    }

    #[must_use]
    pub fn plugin_selected_skill_ids(&self, plugin: &PluginConfig) -> BTreeSet<String> {
        let mut ids: BTreeSet<String> = match plugin.skills.source {
            ComponentSource::Explicit => plugin.skills.include.iter().cloned().collect(),
            ComponentSource::Instance => self
                .skills
                .skills
                .keys()
                .filter(|k| !plugin.skills.exclude.iter().any(|ex| ex == *k))
                .cloned()
                .collect(),
        };

        let selected_agent = |name: &str| match plugin.agents.source {
            ComponentSource::Explicit => plugin.agents.include.iter().any(|inc| inc == name),
            ComponentSource::Instance => !plugin.agents.exclude.iter().any(|ex| ex == name),
        };
        for (name, agent) in &self.agents {
            if selected_agent(name) {
                ids.extend(agent.metadata.skills.include.iter().cloned());
            }
        }

        ids
    }

    #[must_use]
    pub fn marketplace_skill_members(&self, marketplace: &MarketplaceConfig) -> BTreeSet<String> {
        self.marketplace_plugin_configs(marketplace)
            .into_iter()
            .flat_map(|plugin| self.plugin_selected_skill_ids(plugin))
            .collect()
    }
}
