//! [`AgentHttpSurface`]: the well-known agent-card router the API mounts for
//! the `agent-http` member with its own layering.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_agent::services::registry::AgentCardSite;
use systemprompt_extension::router::{
    AgentRouteState, AgentSurface, AgentSurfaceError, AgentSurfaceRoutes,
};
use systemprompt_manifest::services::ServicesView;

use super::agent_cards::{self, AgentCardsState};

/// The `agent-http` member's [`AgentSurface`].
///
/// The well-known agent cards run over the services view and the open
/// [`AgentCardSite`].
#[derive(Debug, Clone, Copy, Default)]
pub struct AgentHttpSurface;

impl AgentSurface for AgentHttpSurface {
    fn build(&self, state: AgentRouteState<'_>) -> Result<AgentSurfaceRoutes, AgentSurfaceError> {
        let r = &state.resolved;
        let cards = AgentCardsState {
            services: r.get::<ServicesView>()?,
            site: r.get::<Arc<AgentCardSite>>()?,
        };
        Ok(AgentSurfaceRoutes {
            agent_cards: agent_cards::router(cards),
        })
    }
}
