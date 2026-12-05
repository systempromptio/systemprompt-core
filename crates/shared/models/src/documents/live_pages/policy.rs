//! The operator's live-pages policy: the MCP servers, and on each the tools,
//! a page may ask for.
//!
//! Parsed from `<services>/documents/live-pages.yaml`. A server the file does
//! not name is closed to every page, and so is every server when the file is
//! missing ([`LivePagesPolicy::default`]). A tool outside a server's list is
//! answered `blocked_by_policy` at call time and refused at declaration time.
//! A server's optional `display_name` is the name its viewer is shown. A
//! server's optional `reads` names the allowed tools the operator vouches
//! for as reads: a page calls them with the viewer's consent and no
//! per-call approval. Every other tool, an unknown or renamed one included,
//! is a write; absent `reads` means none.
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
    reads: BTreeMap<McpServerId, BTreeSet<McpToolName>>,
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
    reads: Vec<McpToolName>,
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
        let mut servers = BTreeMap::new();
        let mut names = BTreeMap::new();
        let mut reads = BTreeMap::new();
        for (server, rule) in file.live_pages.servers {
            if let Some(name) = rule.display_name.as_deref().map(str::trim)
                && !name.is_empty()
            {
                names.insert(server.clone(), name.to_owned());
            }
            if !rule.reads.is_empty() {
                reads.insert(server.clone(), rule.reads.into_iter().collect());
            }
            let allowed = match rule.tools {
                ToolRule::Every(EveryTool::All) => Allowed::Every,
                ToolRule::Listed(tools) => Allowed::Listed(tools.into_iter().collect()),
            };
            servers.insert(server, allowed);
        }
        Ok(Self {
            servers,
            names,
            reads,
        })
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
    pub fn lists_read(&self, server: &McpServerId, tool: &McpToolName) -> bool {
        self.allows(server, tool)
            && self
                .reads
                .get(server)
                .is_some_and(|reads| reads.contains(tool))
    }
}
