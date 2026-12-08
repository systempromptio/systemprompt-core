//! The scope a subagent session is held to: the skill and MCP server filters
//! of the agent that started it, kept in the child session's metadata so every
//! step of the child (and every later turn) narrows its own agent by them.
//!
//! A child's agent is resolved by name at each step, so the parent's filters
//! cannot travel on the agent itself; they are written once, when the child
//! session is created, and read back by [`narrow`]. A stored scope that can no
//! longer be read refuses every skill and server rather than widen the child.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_models::session::{JsonMap, Session};

use crate::config::{AgentDef, ToolFilter};

const SCOPE_KEY: &str = "agent_scope";

/// The skill and MCP server filters of the agent a subagent was started by.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ParentScope {
    pub(crate) skills: ToolFilter,
    pub(crate) mcp_servers: ToolFilter,
}

impl ParentScope {
    pub(crate) fn of(agent: &AgentDef) -> Self {
        Self {
            skills: agent.skills.clone(),
            mcp_servers: agent.mcp_servers.clone(),
        }
    }

    fn refuse_all() -> Self {
        let none = ToolFilter {
            allow: Vec::new(),
            deny: vec!["*".to_owned()],
            within: Vec::new(),
        };
        Self {
            skills: none.clone(),
            mcp_servers: none,
        }
    }

    pub(crate) fn narrow(&self, agent: &mut AgentDef) {
        agent.skills = agent.skills.narrowed_by(&self.skills);
        agent.mcp_servers = agent.mcp_servers.narrowed_by(&self.mcp_servers);
    }

    // JSON: the session metadata holding the scope, written at the child's
    // creation.
    pub(crate) fn metadata(&self) -> JsonMap {
        let mut metadata = JsonMap::new();
        match serde_json::to_value(self) {
            Ok(value) => {
                metadata.insert(SCOPE_KEY.to_owned(), value);
            },
            Err(error) => {
                tracing::warn!(%error, "a subagent scope could not be encoded; the child is held to none");
                if let Ok(value) = serde_json::to_value(Self::refuse_all()) {
                    metadata.insert(SCOPE_KEY.to_owned(), value);
                }
            },
        }
        metadata
    }
}

/// Narrows the agent a session runs by the scope its metadata holds; a root
/// session, which holds none, keeps its agent as defined.
pub(crate) fn narrow(agent: &mut AgentDef, session: &Session) {
    let Some(value) = session.metadata.get(SCOPE_KEY) else {
        return;
    };
    let scope = serde_json::from_value::<ParentScope>(value.clone()).unwrap_or_else(|error| {
        tracing::warn!(session = %session.id, %error, "a subagent scope is unreadable; the child is held to none");
        ParentScope::refuse_all()
    });
    scope.narrow(agent);
}
