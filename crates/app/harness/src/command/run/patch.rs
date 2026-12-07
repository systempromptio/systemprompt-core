//! The engine patch of a run's agent: the owner's override and the agent
//! prompt the run was given, as one [`AgentOverride`].
//!
//! An override's prompt wins over the agent prompt; its model replaces the
//! agent's; its skill and MCP server scopes replace the agent's filters. A
//! run that names no agent, or one with nothing to change, patches nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::config::{AgentOverride, ToolFilter};
use systemprompt_models::sessions::NameScope;

use super::RunRequest;

fn filter(scope: &NameScope) -> ToolFilter {
    ToolFilter {
        allow: scope.allow.clone(),
        deny: scope.deny.clone(),
        within: Vec::new(),
    }
}

#[must_use]
pub(super) fn agent_patch(request: &RunRequest) -> Option<(&str, AgentOverride)> {
    let agent = request.agent.as_deref()?;
    let spec = request.agent_override.as_ref();
    let prompt = spec
        .and_then(|spec| spec.prompt.clone())
        .or_else(|| request.agent_prompt.clone());
    let patch = AgentOverride {
        prompt,
        model: spec.and_then(|spec| spec.model.clone()),
        skills: spec.and_then(|spec| spec.skills.as_ref()).map(filter),
        mcp_servers: spec.and_then(|spec| spec.mcp_servers.as_ref()).map(filter),
        ..AgentOverride::default()
    };
    (patch != AgentOverride::default()).then_some((agent, patch))
}
