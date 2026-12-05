//! [`ScheduleAgents`]: whether a schedule's owner may run its agent.
//!
//! A schedule names an agent the instance's registry holds enabled, and the
//! owner's permissions must satisfy the agent's declared scopes under
//! [`Permission::admits`], the rule the proxy applies to an interactive
//! request. The owner's permissions are the ones an interactive token
//! carries for their stored roles ([`BaseRoles::permissions_for`]); an owner
//! who no longer exists holds none. The check runs at create, edit and every
//! fire, so a schedule whose owner lost access to its agent never starts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_identifiers::{AgentName, UserId};
use systemprompt_models::auth::{BaseRoles, Permission};
use systemprompt_traits::{AgentRegistryProvider, RegistryError};
use systemprompt_users::UserRepository;

use super::error::{ScheduleError, ScheduleResult};

#[derive(Clone)]
pub struct ScheduleAgents {
    agents: Arc<dyn AgentRegistryProvider>,
    users: Arc<UserRepository>,
}

impl std::fmt::Debug for ScheduleAgents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScheduleAgents").finish_non_exhaustive()
    }
}

impl ScheduleAgents {
    #[must_use]
    pub const fn new(agents: Arc<dyn AgentRegistryProvider>, users: Arc<UserRepository>) -> Self {
        Self { agents, users }
    }

    pub async fn admit(&self, owner: &UserId, agent: &AgentName) -> ScheduleResult<()> {
        let info = match self.agents.get_agent(agent.as_str()) {
            Ok(info) if info.enabled => info,
            Ok(_) | Err(RegistryError::NotFound { .. }) => {
                return Err(ScheduleError::UnknownAgent(agent.clone()));
            },
            Err(error) => return Err(ScheduleError::AgentRegistry(error)),
        };
        let held = if info.oauth.required {
            self.users
                .find_by_id(owner)
                .await
                .map_err(|error| ScheduleError::OwnerLookup(Box::new(error)))?
                .map(|user| BaseRoles::permissions_for(&user.roles))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if Permission::admits(&info.oauth.scopes, info.oauth.required, &held) {
            Ok(())
        } else {
            Err(ScheduleError::AgentNotPermitted(agent.clone()))
        }
    }
}
