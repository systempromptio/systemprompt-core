//! The caller's own default agent: read it, set it, clear it.
//!
//! `GET` answers `{"agent": "<name>" | null}`; `PUT` takes `{"agent":
//! "<name>"}` and answers the same; `DELETE` clears it and answers `{"agent":
//! null}`. The subject is always the authenticated caller. An agent is written
//! only when it is one the caller may use: known to the agent registry,
//! enabled, and, when it requires OAuth, admitting the permissions the caller's
//! roles carry. A stored agent that no longer passes that check reads as
//! `null`. An unknown, disabled or malformed name is refused with 400, an agent
//! the caller may not use with 403, and a composition without an agent registry
//! answers 503 to a write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Extension, State};
use serde::{Deserialize, Serialize};
use systemprompt_extension::router::ApiHttpError;
use systemprompt_identifiers::{AgentName, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::{BaseRoles, Permission};
use systemprompt_traits::RegistryError;

use super::SessionsState;

const INVALID_BODY: &str = "the body must be {\"agent\": \"<agent name>\"}";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefaultAgentBody {
    pub agent: Option<AgentName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetDefaultAgentBody {
    pub agent: AgentName,
}

enum Usable {
    Yes,
    Unknown,
    Disabled,
    Withheld,
}

async fn usable(
    state: &SessionsState,
    user_id: &UserId,
    agent: &AgentName,
) -> Result<Usable, ApiHttpError> {
    let Some(registry) = state.agents.as_ref() else {
        return Err(ApiError::service_unavailable("No agent registry is configured").into());
    };
    let info = match registry.get_agent(agent.as_str()) {
        Ok(info) => info,
        Err(RegistryError::NotFound { .. }) => return Ok(Usable::Unknown),
        Err(e) => return Err(ApiError::internal("Failed to read the agent registry", e).into()),
    };
    if !info.enabled {
        return Ok(Usable::Disabled);
    }
    let roles = match state.users.find_by_id(user_id).await {
        Ok(Some(user)) => user.roles,
        Ok(None) => return Ok(Usable::Withheld),
        Err(e) => return Err(ApiError::internal("Failed to read the caller", e).into()),
    };
    let held = BaseRoles::permissions_for(&roles);
    if Permission::admits(&info.oauth.scopes, info.oauth.required, &held) {
        Ok(Usable::Yes)
    } else {
        Ok(Usable::Withheld)
    }
}

pub async fn get_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
) -> Result<Json<DefaultAgentBody>, ApiHttpError> {
    let user_id = req_ctx.user_id();
    let stored = match state.users.default_agent(user_id).await {
        Ok(stored) => stored,
        Err(e) => return Err(ApiError::internal("Failed to read the default agent", e).into()),
    };
    let agent = match stored {
        Some(agent) if state.agents.is_some() => match usable(&state, user_id, &agent).await? {
            Usable::Yes => Some(agent),
            Usable::Unknown | Usable::Disabled | Usable::Withheld => None,
        },
        _ => None,
    };
    Ok(Json(DefaultAgentBody { agent }))
}

pub async fn set_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    body: Result<Json<SetDefaultAgentBody>, JsonRejection>,
) -> Result<Json<DefaultAgentBody>, ApiHttpError> {
    let Ok(Json(body)) = body else {
        return Err(ApiHttpError::bad_request(INVALID_BODY));
    };
    let user_id = req_ctx.user_id();
    match usable(&state, user_id, &body.agent).await? {
        Usable::Yes => {},
        Usable::Unknown => return Err(ApiHttpError::bad_request("unknown agent")),
        Usable::Disabled => return Err(ApiHttpError::bad_request("the agent is disabled")),
        Usable::Withheld => {
            return Err(ApiError::forbidden("the caller may not use this agent").into());
        },
    }
    if let Err(e) = state.users.set_default_agent(user_id, &body.agent).await {
        return Err(ApiError::internal("Failed to set the default agent", e).into());
    }
    Ok(Json(DefaultAgentBody {
        agent: Some(body.agent),
    }))
}

pub async fn clear_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
) -> Result<Json<DefaultAgentBody>, ApiHttpError> {
    if let Err(e) = state.users.clear_default_agent(req_ctx.user_id()).await {
        return Err(ApiError::internal("Failed to clear the default agent", e).into());
    }
    Ok(Json(DefaultAgentBody { agent: None }))
}
