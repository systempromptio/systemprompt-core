//! Agent component projection: selecting a plugin's agents from the resolved
//! catalogue and laying them out as `agents/<id>.md`.
//!
//! An agent whose entry names this plugin as its kit carries the kit in its
//! front matter: `skills` (the bundle names of the plugin's resolved skills)
//! and `mcpServers` (the plugin's enabled MCP servers), so a host scopes the
//! agent to them. An empty list is left out, as is every key for an agent with
//! no kit plugin: an absent key means unscoped. The agent's own `tools` and
//! `eager` filters are written whatever plugin delivers it, as `allow` and
//! `deny` lists, so a bundled agent defers the same tools as one a host
//! projects from the manifest.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{AgentId, ModelId};
use systemprompt_manifest::services::PluginConfig;
use systemprompt_models::bridge::manifest::AgentEntry;
use systemprompt_models::plugin::{ComponentSource, ToolPatterns};

use super::skills::{resolve_skill_ids, targets_bundle_hosts};
use super::{BundleContent, BundleFile, PluginBundle};

pub(crate) fn resolve_agents(config: &PluginConfig, agents: &[AgentEntry]) -> Vec<AgentId> {
    match config.agents.source {
        ComponentSource::Explicit => config
            .agents
            .include
            .iter()
            .cloned()
            .map(AgentId::new)
            .collect(),
        ComponentSource::Instance => agents
            .iter()
            .map(|a| a.id.clone())
            .filter(|id| !config.agents.exclude.iter().any(|ex| ex == id.as_str()))
            .collect(),
    }
}

#[derive(Debug, Default)]
struct Kit {
    skills: Vec<String>,
    mcp_servers: Vec<String>,
}

pub(super) fn append_agent_files(
    config: &PluginConfig,
    content: &BundleContent<'_>,
    agent_ids: &[AgentId],
    bundle: &mut PluginBundle,
) {
    let kit = plugin_kit(config, content, agent_ids);
    for agent in content.agents.iter().filter(|a| agent_ids.contains(&a.id)) {
        let own = agent.plugin.as_ref() == Some(&config.id);
        bundle.insert(
            format!("agents/{}.md", agent.id.as_str()),
            BundleFile {
                bytes: agent_md(agent, own.then_some(&kit)).into_bytes(),
                executable: false,
            },
        );
    }
}

fn plugin_kit(config: &PluginConfig, content: &BundleContent<'_>, agent_ids: &[AgentId]) -> Kit {
    let selected = resolve_skill_ids(config, content, agent_ids);
    let skills = content
        .skills
        .iter()
        .filter(|s| selected.contains(&s.id) && targets_bundle_hosts(&s.hosts))
        .map(|s| s.id.as_str().replace('_', "-"))
        .collect();
    let mcp_servers = config
        .mcp_servers
        .include
        .iter()
        .filter(|name| {
            content
                .mcp_servers
                .iter()
                .any(|server| server.name.as_str() == name.as_str())
        })
        .cloned()
        .collect();
    Kit {
        skills,
        mcp_servers,
    }
}

fn agent_md(agent: &AgentEntry, kit: Option<&Kit>) -> String {
    let body = match agent.system_prompt.as_deref().map(str::trim) {
        Some(prompt) if !prompt.is_empty() => prompt.to_owned(),
        _ => format!("# {}\n\n{}", agent.display_name, agent.description),
    };
    let mut front = format!(
        "---\nname: {}\ndescription: \"{}\"\n",
        agent.id.as_str(),
        agent.description.replace('"', "\\\"")
    );
    if let Some(model) = agent
        .model
        .as_ref()
        .map(ModelId::as_str)
        .filter(|m| !m.is_empty())
    {
        front.push_str(&format!("model: \"{}\"\n", model.replace('"', "\\\"")));
    }
    if let Some(kit) = kit {
        push_list(&mut front, "skills", &kit.skills);
        push_list(&mut front, "mcpServers", &kit.mcp_servers);
    }
    push_filter(&mut front, "tools", &agent.tools);
    push_filter(&mut front, "eager", &agent.eager);
    format!("{front}---\n\n{body}\n")
}

fn push_list(front: &mut String, key: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    front.push_str(&format!("{key}:\n"));
    for item in items {
        front.push_str(&format!("  - \"{}\"\n", item.replace('"', "\\\"")));
    }
}

fn push_filter(front: &mut String, key: &str, patterns: &ToolPatterns) {
    if patterns.is_empty() {
        return;
    }
    front.push_str(&format!("{key}:\n"));
    for (side, items) in [("allow", &patterns.include), ("deny", &patterns.exclude)] {
        if items.is_empty() {
            continue;
        }
        front.push_str(&format!("  {side}:\n"));
        for item in items {
            front.push_str(&format!("    - \"{}\"\n", item.replace('"', "\\\"")));
        }
    }
}
