//! A live page's manifest: the capabilities it declares, in the shape of the
//! artifact runtime contract ([`CONTRACT_VERSION`]).
//!
//! `{mcp: {servers: [{server, tools}]}, artifact: {publish?}, user:
//! {scopes?}}`. Each server lists the tools the page calls on it; `artifact`
//! lets the page republish itself unless `publish` is `false`; `user` lets
//! it know who is viewing. Any other capability is refused rather than
//! ignored, so a page never counts on one that will not answer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{McpServerId, McpToolName};

pub const CONTRACT_VERSION: &str = "0.2.99";

const MAX_NAME_BYTES: usize = 128;
pub const MAX_SERVERS: usize = 16;
pub const MAX_TOOLS: usize = 64;

/// What a live page declares it uses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpDeclaration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<ArtifactDeclaration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<UserDeclaration>,
}

/// The MCP servers a page declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpDeclaration {
    pub servers: Vec<ServerDeclaration>,
}

/// One declared server and the tools the page calls on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerDeclaration {
    pub server: McpServerId,
    pub tools: Vec<McpToolName>,
}

/// Whether the page may republish itself.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactDeclaration {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish: Option<bool>,
}

/// What the page may learn about its viewer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserDeclaration {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<UserScope>,
}

/// One part of the viewer a page may be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserScope {
    Profile,
    Email,
}

/// Why a declaration was not recorded, in words the agent can act on.
#[derive(Debug, thiserror::Error)]
pub enum DeclarationRefused {
    #[error(
        "`capabilities` is {{mcp: {{servers: [{{server, tools}}]}}, artifact: {{}}, user: {{}}}}; \
         this instance offers no other capability: {0}"
    )]
    Shape(#[from] serde_json::Error),
    #[error("`mcp.servers` lists 1 to {MAX_SERVERS} servers; leave `mcp` out to declare none")]
    ServerCount,
    #[error("`{0}` is not a server name, or is listed twice")]
    ServerName(McpServerId),
    #[error("`{0}` lists 1 to {MAX_TOOLS} tools: the ones the page calls")]
    ToolCount(McpServerId),
    #[error("`{tool}` on `{server}` is not a tool name, or is listed twice")]
    ToolName {
        server: McpServerId,
        tool: McpToolName,
    },
}

impl Capabilities {
    pub fn parse(json: &str) -> Result<Self, DeclarationRefused> {
        let capabilities: Self = serde_json::from_str(json)?;
        capabilities.check_shape()?;
        Ok(capabilities)
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.mcp.is_none() && self.artifact.is_none() && self.user.is_none()
    }

    #[must_use]
    pub fn servers(&self) -> &[ServerDeclaration] {
        self.mcp.as_ref().map_or(&[], |mcp| mcp.servers.as_slice())
    }

    #[must_use]
    pub fn server(&self, server: &McpServerId) -> Option<&ServerDeclaration> {
        self.servers()
            .iter()
            .find(|declared| &declared.server == server)
    }

    #[must_use]
    pub fn declares(&self, server: &McpServerId, tool: &McpToolName) -> bool {
        self.server(server)
            .is_some_and(|declared| declared.tools.contains(tool))
    }

    #[must_use]
    pub fn publishes(&self) -> bool {
        self.artifact
            .as_ref()
            .is_some_and(|artifact| artifact.publish != Some(false))
    }

    pub fn check_shape(&self) -> Result<(), DeclarationRefused> {
        let Some(mcp) = &self.mcp else {
            return Ok(());
        };
        if mcp.servers.is_empty() || mcp.servers.len() > MAX_SERVERS {
            return Err(DeclarationRefused::ServerCount);
        }
        let mut seen = BTreeSet::new();
        for declared in &mcp.servers {
            if !is_name(declared.server.as_str()) || !seen.insert(declared.server.as_str()) {
                return Err(DeclarationRefused::ServerName(declared.server.clone()));
            }
            if declared.tools.is_empty() || declared.tools.len() > MAX_TOOLS {
                return Err(DeclarationRefused::ToolCount(declared.server.clone()));
            }
            let mut tools = BTreeSet::new();
            if let Some(bad) = declared
                .tools
                .iter()
                .find(|tool| !is_name(tool.as_str()) || !tools.insert(tool.as_str()))
            {
                return Err(DeclarationRefused::ToolName {
                    server: declared.server.clone(),
                    tool: bad.clone(),
                });
            }
        }
        Ok(())
    }
}

// Why: MCP's tool-name alphabet also covers every server key an instance
// declares, and it bounds what a manifest and an audit row can hold.
#[must_use]
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_BYTES
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}
