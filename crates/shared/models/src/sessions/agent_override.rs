//! [`AgentOverrideSpec`]: what one owner changes about one agent for the
//! `Remote` roles it runs for them, above every settings layer.
//!
//! An install's override source names it per owner and agent; the instance
//! writes it as JSON to [`AGENT_OVERRIDE_FILE`] in the session's data root
//! and the role reads it from there only. Every field is optional and an
//! absent one leaves the agent as it is defined. A set prompt replaces the
//! agent's own; a set scope replaces the agent's skill or MCP server filter
//! (a non-empty `allow` is exclusive, `deny` always wins).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

pub const AGENT_OVERRIDE_FILE: &str = "agent-override.json";

/// The names an agent may use: a non-empty `allow` admits only those, and
/// `deny` refuses its names whatever `allow` says. Both empty admit every
/// name.
///
/// Names are wildcard patterns compared without regard to case but otherwise
/// exactly, so `-` and `_` differ. For `skills` a name is the skill's
/// bundle name, its `SKILL.md` `name` and directory: the skill id with every
/// `_` turned into `-`. For `mcp_servers` a name is the key the MCP server
/// is configured under (as a plugin's `mcp_servers` lists it), unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NameScope {
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

/// One owner's override of one agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentOverrideSpec {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skills: Option<NameScope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp_servers: Option<NameScope>,
}

impl AgentOverrideSpec {
    pub fn encode(&self) -> Result<Vec<u8>, serde_json::Error> {
        serde_json::to_vec(self)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.prompt.is_none()
            && self.model.is_none()
            && self.skills.is_none()
            && self.mcp_servers.is_none()
    }
}
