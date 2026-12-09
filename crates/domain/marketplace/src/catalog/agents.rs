//! Projects configured agents into the signed `AgentEntry` records the manifest
//! carries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{AgentId, AgentName, ModelId, PluginId, ProviderId};
use systemprompt_manifest::services::{AgentConfig, ServicesConfig};
use systemprompt_models::bridge::manifest::AgentEntry;
use systemprompt_models::plugin::ComponentSource;

use crate::error::MarketplaceError;

#[must_use]
pub fn load_agents(services: &ServicesConfig, api_external_url: &str) -> Vec<AgentEntry> {
    let base = api_external_url.trim_end_matches('/');
    let mut keys: Vec<&String> = services
        .agents
        .iter()
        .filter(|(_, cfg)| cfg.enabled)
        .map(|(k, _)| k)
        .collect();
    keys.sort();

    let mut out = Vec::with_capacity(keys.len());
    for key in keys {
        let cfg = &services.agents[key];
        match build_agent_entry(key, cfg, base) {
            Ok(mut entry) => {
                entry.plugin = owning_plugin(services, key);
                out.push(entry);
            },
            Err(e) => {
                tracing::warn!(
                    agent = %key,
                    error = %e,
                    "manifest: failed to build agent entry; skipping"
                );
            },
        }
    }
    out
}

fn build_agent_entry(
    key: &str,
    cfg: &AgentConfig,
    base: &str,
) -> Result<AgentEntry, MarketplaceError> {
    let id = AgentId::new(key);
    let name = AgentName::try_new(cfg.name.clone())
        .map_err(|e| MarketplaceError::catalog("agent name", e))?;
    let endpoint = if cfg.endpoint.starts_with("http://") || cfg.endpoint.starts_with("https://") {
        cfg.endpoint.clone()
    } else if cfg.endpoint.is_empty() {
        format!("{base}/api/v1/agents/{}", cfg.name)
    } else {
        format!("{base}{}", cfg.endpoint)
    };

    let display_name = cfg.card.display_name.clone();
    let description = cfg.card.description.clone();
    let version = cfg.card.version.clone();

    Ok(AgentEntry {
        id,
        name,
        display_name,
        description,
        version,
        endpoint,
        enabled: cfg.enabled,
        is_default: cfg.default,
        is_primary: cfg.is_primary,
        provider: cfg.metadata.provider.clone().map(ProviderId::new),
        model: cfg.metadata.model.clone().map(ModelId::new),
        mcp_servers: cfg.metadata.mcp_servers.clone(),
        skills: cfg.metadata.skills.clone(),
        tags: cfg.tags.clone(),
        system_prompt: cfg.metadata.system_prompt.clone(),
        plugin: None,
        tools: cfg.metadata.tools.clone(),
        eager: cfg.metadata.eager.clone(),
    })
}

// Why: an agent's kit is the plugin whose explicit `agents` list names it; a
// plugin sharing the agent's id wins, then the first by id. No such plugin
// leaves the entry without one, which is the default and changes nothing.
fn owning_plugin(services: &ServicesConfig, key: &str) -> Option<PluginId> {
    let mut owners: Vec<&String> = services
        .plugins
        .iter()
        .filter(|(_, plugin)| {
            plugin.enabled
                && plugin.agents.source == ComponentSource::Explicit
                && plugin.agents.include.iter().any(|id| id == key)
        })
        .map(|(id, _)| id)
        .collect();
    owners.sort();
    owners
        .iter()
        .find(|id| id.as_str() == key)
        .or_else(|| owners.first())
        .map(|id| PluginId::new(id.as_str()))
}
