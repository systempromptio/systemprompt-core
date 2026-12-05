//! [`ScheduleAgents`]: whether a schedule's owner may name its agent.
//!
//! A schedule names an agent the instance's registry holds enabled, and one
//! whose declared user-role scopes the owner's roles grant; a scope that is
//! not a user role (`a2a`, `mcp`) is the audience the started session's
//! token carries, not a gate on the person. A create or edit that fails
//! either check is refused, so no schedule is stored that could never start.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::str::FromStr;
use std::sync::Arc;

use systemprompt_identifiers::{AgentName, UserId};
use systemprompt_models::auth::{BaseRoles, Permission};
use systemprompt_traits::{AgentInfo, AgentRegistryProvider, RegistryError};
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
        let roles = self
            .users
            .find_by_id(owner)
            .await
            .map_err(|error| ScheduleError::OwnerLookup(Box::new(error)))?
            .map(|user| user.roles)
            .unwrap_or_default();
        if may_run(&info, &roles) {
            Ok(())
        } else {
            Err(ScheduleError::AgentNotPermitted(agent.clone()))
        }
    }
}

#[must_use]
pub fn may_run(info: &AgentInfo, roles: &[String]) -> bool {
    let gates: Vec<&str> = info
        .oauth
        .scopes
        .iter()
        .map(String::as_str)
        .filter(|scope| gates_a_person(scope))
        .collect();
    if !info.oauth.required || gates.is_empty() {
        return true;
    }
    let held = BaseRoles::permission_for(roles);
    gates.iter().any(|scope| {
        roles.iter().any(|role| role == scope)
            || Permission::from_str(scope).is_ok_and(|required| held.grants(&required))
    })
}

fn gates_a_person(scope: &str) -> bool {
    match Permission::from_str(scope) {
        Ok(permission) => permission.is_user_role(),
        Err(_) => true,
    }
}
