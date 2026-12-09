//! Agent files projected from the manifest's own `agents` entries.
//!
//! Only an enabled agent whose entry names its kit plugin is projected, and
//! only when no plugin bundle already delivers `agents/<id>.md` (a bundle's
//! file carries the same kit and wins). The file is the bundle's agent file
//! shape: `name`, `description`, `model` when set, then `skills` (the
//! directories of the projected skills that plugin owns), `mcpServers` (the
//! agent's servers the manifest manages), and the `tools` and `eager` tool
//! filters (`allow` from the entry's `include`, `deny` from its
//! `exclude`), an empty list or filter left out, with `mode: subagent` first
//! as for bundle agents. The first entry for an id wins; an
//! id that is not a plain id is skipped with a warning. An entry without a kit
//! plugin is not projected, so a manifest that names none projects exactly as
//! before.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use systemprompt_device::protocol::manifest::Manifest;
use systemprompt_device::protocol::names::is_plain_id;
use systemprompt_identifiers::{ModelId, PluginId, SkillId};
use systemprompt_models::bridge::manifest::AgentEntry;
use systemprompt_models::plugin::ToolPatterns;

use crate::projection::bundle::{as_subagent, is_owned_path};
use crate::projection::model::{BundleFile, SkillFile};

pub(crate) fn project(
    manifest: &Manifest,
    skills: &[SkillFile],
    skill_owners: &BTreeMap<SkillId, PluginId>,
    delivered: &[BundleFile],
    warnings: &mut Vec<String>,
) -> Vec<BundleFile> {
    let mut out: Vec<BundleFile> = Vec::new();
    for agent in &manifest.agents {
        let Some(plugin) = agent.plugin.as_ref().filter(|_| agent.enabled) else {
            continue;
        };
        let id = agent.id.as_str();
        let path = format!("agents/{id}.md");
        if !is_plain_id(id) || !is_owned_path(&path) {
            warnings.push(format!("agent {id:?} skipped: its id is not a plain id"));
            continue;
        }
        if delivered.iter().chain(&out).any(|file| file.path == path) {
            continue;
        }
        let skill_dirs: Vec<String> = skills
            .iter()
            .filter(|file| skill_owners.get(&file.id) == Some(plugin))
            .map(|file| file.dir.clone())
            .collect();
        let servers: Vec<String> = agent
            .mcp_servers
            .include
            .iter()
            .filter(|name| {
                manifest
                    .managed_mcp_servers
                    .iter()
                    .any(|server| server.name.as_str() == name.as_str())
            })
            .cloned()
            .collect();
        let markdown = agent_md(agent, &skill_dirs, &servers);
        out.push(BundleFile {
            path,
            bytes: as_subagent(&markdown).into_bytes(),
        });
    }
    out
}

fn agent_md(agent: &AgentEntry, skills: &[String], servers: &[String]) -> String {
    let body = match agent.system_prompt.as_deref().map(str::trim) {
        Some(prompt) if !prompt.is_empty() => prompt.to_owned(),
        _ => format!("# {}\n\n{}", agent.display_name, agent.description),
    };
    let mut front = format!(
        "---\nname: {}\ndescription: {}\n",
        agent.id.as_str(),
        quoted(&agent.description)
    );
    if let Some(model) = agent
        .model
        .as_ref()
        .map(ModelId::as_str)
        .filter(|m| !m.is_empty())
    {
        front.push_str(&format!("model: {}\n", quoted(model)));
    }
    push_list(&mut front, "skills", skills);
    push_list(&mut front, "mcpServers", servers);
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
        front.push_str(&format!("  - {}\n", quoted(item)));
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
            front.push_str(&format!("    - {}\n", quoted(item)));
        }
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\\\""))
}
