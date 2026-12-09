//! [`HeldTargets`]: which managed MCP server and tool a remote role may hold
//! a call for.
//!
//! The role names the target of a held call itself, and the instance does
//! not trust it. A target is taken only when it is well formed
//! ([`HeldTarget::is_well_formed`]: no two targets then share a governed
//! name) and either its server is an enabled internal server of the
//! instance's services (the proxy still authorises the role's credential on
//! that server for every call it sends) or it is one of the engine's own
//! Drive writes ([`DriveWrite::is_engine_write`]), which the document routes
//! hold. No manifest server may take the engine's name, so the two cannot
//! collide.
//!
//! [`HeldTargets::hook_plugin`] names the plugin a role's governance hook
//! token is minted for: an enabled plugin with governance hooks, the one that
//! ships the role's agent first, else the first by id (the harness reports
//! tool calls to its manifest's governance plugin, so a token for any other
//! plugin would be refused).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::{ProvideError, Resolved};
use systemprompt_identifiers::{AgentName, PluginId};
use systemprompt_manifest::services::ServicesView;
use systemprompt_models::sessions::{DriveWrite, HeldTarget};

/// The instance's managed MCP servers, as a remote role's held call is
/// checked against them.
#[derive(Debug, Clone)]
pub struct HeldTargets {
    services: ServicesView,
}

impl HeldTargets {
    #[must_use]
    pub const fn new(services: ServicesView) -> Self {
        Self { services }
    }

    pub fn provide(r: &Resolved<'_>) -> Result<Self, ProvideError> {
        Ok(Self::new(r.get::<ServicesView>()?))
    }

    #[must_use]
    pub fn hook_plugin(&self, agent: &AgentName) -> Option<PluginId> {
        let config = self.services.config();
        let mut governing: Vec<(&String, bool)> = config
            .plugins
            .iter()
            .filter(|(_, plugin)| plugin.enabled && plugin.hooks.governance)
            .map(|(id, plugin)| {
                let ships = plugin
                    .agents
                    .include
                    .iter()
                    .any(|name| name == agent.as_str());
                (id, ships)
            })
            .collect();
        governing.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        governing.first().map(|(id, _)| PluginId::new(id.as_str()))
    }

    #[must_use]
    pub fn admits(&self, target: &HeldTarget) -> bool {
        target.is_well_formed()
            && (DriveWrite::is_engine_write(target)
                || self
                    .services
                    .config()
                    .enabled_internal_mcp(target.server.as_str())
                    .is_some())
    }
}
