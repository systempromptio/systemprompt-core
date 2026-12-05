//! The operator's live-pages policy: the MCP servers, and on each the tools,
//! a page may ask for.
//!
//! Parsed from `<services>/documents/live-pages.yaml`. A server the file does
//! not name is closed to every page, and so is every server when the file is
//! missing ([`LivePagesPolicy::default`]). A tool outside a server's list is
//! answered `blocked_by_policy` at call time and refused at declaration time.
//! A server's optional `display_name` is the name its viewer is shown.
//!
//! A server's optional `reads` names the allowed tools the operator vouches
//! for as reads, each as `{tool, schema}`: `schema` pins the digest of the
//! tool's input schema ([`super::schema_digest`]) as the operator saw it. A
//! listed read whose `schema` is absent, or differs from what the server now
//! lists, is a write, so a tool changed under the same name needs the
//! operator to list it again; `reads` vouches for a contract, not a name.
//! `reads_per_minute` bounds the calls one viewer makes without an approval
//! on one document and server; absent, it is 0 and every call is a write.
//! Each node counts the budget on its own, so N nodes allow up to N ×
//! `reads_per_minute`. The budget is per viewer, document and server, so a
//! viewer who consented on M documents may make M × `reads_per_minute` reads
//! of one server; the window is the fixed calendar minute, so up to twice the
//! budget can run across a minute boundary. The pin covers the input schema
//! only: a server can change what a tool does, its description or its output
//! under the same schema, and the operator's listing still holds.
//! Every other tool, an unknown or renamed one included, is a write. A
//! `reads` entry the server's `tools` does not allow, or a tool named twice
//! in `tools` or `reads`, refuses the file.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use systemprompt_identifiers::{McpServerId, McpToolName};

pub const POLICY_DIR: &str = "documents";
pub const POLICY_FILE: &str = "live-pages.yaml";

/// Which servers and tools a live page may reach; empty denies everything.
#[derive(Debug, Clone, Default)]
pub struct LivePagesPolicy {
    servers: BTreeMap<McpServerId, Allowed>,
    names: BTreeMap<McpServerId, String>,
    reads: BTreeMap<McpServerId, BTreeMap<McpToolName, Option<String>>>,
    budgets: BTreeMap<McpServerId, u32>,
}

#[derive(Debug, Clone)]
enum Allowed {
    Every,
    Listed(BTreeSet<McpToolName>),
}

/// Why a live-pages policy file was not accepted.
#[derive(Debug, thiserror::Error)]
pub enum LivePagesPolicyError {
    #[error("the live-pages policy does not parse: {0}")]
    Parse(#[from] serde_yaml::Error),
    #[error("the live-pages policy lists `{tool}` on `{server}` as a read its tools do not allow")]
    ReadNotAllowed {
        server: McpServerId,
        tool: McpToolName,
    },
    #[error("the live-pages policy names `{tool}` on `{server}` twice")]
    Duplicate {
        server: McpServerId,
        tool: McpToolName,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    live_pages: Section,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    #[serde(default)]
    servers: BTreeMap<McpServerId, ServerRule>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerRule {
    tools: ToolRule,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    reads: Vec<ReadEntry>,
    #[serde(default)]
    reads_per_minute: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadEntry {
    tool: McpToolName,
    #[serde(default)]
    schema: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum ToolRule {
    Every(EveryTool),
    Listed(Vec<McpToolName>),
}

#[derive(Debug, Deserialize)]
enum EveryTool {
    #[serde(rename = "all")]
    All,
}

impl LivePagesPolicy {
    pub fn parse(text: &str) -> Result<Self, LivePagesPolicyError> {
        let file: PolicyFile = serde_yaml::from_str(text)?;
        let mut policy = Self::default();
        for (server, rule) in file.live_pages.servers {
            if let Some(name) = rule.display_name.as_deref().map(str::trim)
                && !name.is_empty()
            {
                policy.names.insert(server.clone(), name.to_owned());
            }
            let allowed = match rule.tools {
                ToolRule::Every(EveryTool::All) => Allowed::Every,
                ToolRule::Listed(tools) => Allowed::Listed(unique(&server, tools)?),
            };
            policy.servers.insert(server.clone(), allowed);
            let mut reads = BTreeMap::new();
            for entry in rule.reads {
                if !policy.allows(&server, &entry.tool) {
                    return Err(LivePagesPolicyError::ReadNotAllowed {
                        server,
                        tool: entry.tool,
                    });
                }
                let schema = entry
                    .schema
                    .map(|schema| schema.trim().to_owned())
                    .filter(|schema| !schema.is_empty());
                if reads.insert(entry.tool.clone(), schema).is_some() {
                    return Err(LivePagesPolicyError::Duplicate {
                        server,
                        tool: entry.tool,
                    });
                }
            }
            if !reads.is_empty() {
                policy.reads.insert(server.clone(), reads);
            }
            if let Some(budget) = rule.reads_per_minute {
                policy.budgets.insert(server, budget);
            }
        }
        Ok(policy)
    }

    #[must_use]
    pub fn allows_server(&self, server: &McpServerId) -> bool {
        self.servers.contains_key(server)
    }

    #[must_use]
    pub fn display_name(&self, server: &McpServerId) -> Option<&str> {
        self.names.get(server).map(String::as_str)
    }

    #[must_use]
    pub fn allows(&self, server: &McpServerId, tool: &McpToolName) -> bool {
        match self.servers.get(server) {
            Some(Allowed::Every) => true,
            Some(Allowed::Listed(tools)) => tools.contains(tool),
            None => false,
        }
    }

    #[must_use]
    pub fn names_read(&self, server: &McpServerId, tool: &McpToolName) -> bool {
        self.allows(server, tool)
            && self
                .reads
                .get(server)
                .is_some_and(|reads| reads.contains_key(tool))
    }

    #[must_use]
    pub fn lists_read(
        &self,
        server: &McpServerId,
        tool: &McpToolName,
        schema_digest: Option<&str>,
    ) -> bool {
        self.allows(server, tool)
            && self
                .reads
                .get(server)
                .and_then(|reads| reads.get(tool))
                .and_then(Option::as_deref)
                .is_some_and(|pinned| schema_digest == Some(pinned))
    }

    #[must_use]
    pub fn reads_per_minute(&self, server: &McpServerId) -> u32 {
        self.budgets.get(server).copied().unwrap_or(0)
    }
}

fn unique(
    server: &McpServerId,
    tools: Vec<McpToolName>,
) -> Result<BTreeSet<McpToolName>, LivePagesPolicyError> {
    let mut held = BTreeSet::new();
    for tool in tools {
        if held.contains(&tool) {
            return Err(LivePagesPolicyError::Duplicate {
                server: server.clone(),
                tool,
            });
        }
        held.insert(tool);
    }
    Ok(held)
}
