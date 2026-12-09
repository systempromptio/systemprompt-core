//! The agents a user's resolved catalogue offers.
//!
//! [`AgentCatalog`] is the agent section of the bridge manifest a user is
//! served, so a Remote start can refuse an agent the caller is not entitled
//! to before it spawns a role that could not load it. The `gateway-http`
//! member builds it over the bridge catalogue and provides it on the sealed
//! `agent-catalog` row conferred on `agent_runs_api`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::UserId;
use systemprompt_models::bridge::manifest::AgentEntry;
use systemprompt_traits::BoxedSource;

/// The agents a user's bridge manifest offers.
///
/// Injected as `dyn AgentCatalog` into the route state, hence
/// `#[async_trait]`.
#[async_trait::async_trait]
pub trait AgentCatalog: Send + Sync {
    async fn offered_agents(&self, user: &UserId) -> Result<Vec<AgentEntry>, BoxedSource>;
}

pub type DynAgentCatalog = Arc<dyn AgentCatalog>;

impl std::fmt::Debug for dyn AgentCatalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AgentCatalog")
    }
}
