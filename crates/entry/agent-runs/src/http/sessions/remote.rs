//! `POST /api/v1/sessions/remote` and `GET /api/v1/sessions/modes`: starting
//! a `Remote` session as the caller, and the modes the calling surface may
//! start.
//!
//! A start the node cannot honour is refused with its typed reason: a mode
//! the instance does not allow is 403, an isolation level this node cannot
//! start is 503, a caller or node at its cap is 429. A node with no remote
//! runtime reports `Remote` unavailable and refuses every start. Where the
//! composition confers the agent catalogue, a start naming an agent the
//! caller's catalogue (the agents their bridge manifest offers) does not hold
//! is refused 403 `agent_not_available` before it takes a place under the
//! cap. The engine's built-in `plan` agent is always offered. A start that
//! names no agent runs the catalogue's default agent (the instance's own
//! default where no catalogue is composed). A `resume_agent` on a start or a
//! steer is held to the same catalogue; an absent one stays absent (the engine
//! picks the agent the session continues as), and `plan` as the resume agent
//! is dropped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_agent_runs::RemoteStartError;
use systemprompt_agent_runs::remote::{PLAN_AGENT, SessionGrants, StartOrigin, mode_report};
use systemprompt_identifiers::{AgentName, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::bridge::manifest::AgentEntry;
use systemprompt_models::sessions::{
    ClientControl, InstanceModePolicy, ModeAvailability, ModeUnavailable, StartRemoteSessionRequest,
};

use super::SessionsState;
use super::caller::{a_person, not_a_role};
use super::error::SessionsHttpError;
use super::query::surface_query;

pub(super) async fn start_remote(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Json(mut body): Json<StartRemoteSessionRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "start a Remote session")?;
    if let Some(agents) = &state.agents {
        let offered = match agents.offered_agents(req_ctx.user_id()).await {
            Ok(offered) => offered,
            Err(source) => return Err(SessionsHttpError::AgentCatalog(source)),
        };
        body.agent = admitted_agent(&offered, body.agent.take())?;
        body.resume_agent = admitted_resume_agent(&offered, body.resume_agent.take())?;
    }
    let handler = state
        .remote
        .as_ref()
        .ok_or(RemoteStartError::RuntimeUnavailable)?;
    let started = handler
        .start(
            req_ctx.user_id(),
            body,
            SessionGrants::Checked(state.decider.clone()),
            StartOrigin::Route,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(started)))
}

pub(super) async fn vet_steer_agent(
    state: &SessionsState,
    owner: &UserId,
    command: &mut ClientControl,
) -> Result<(), SessionsHttpError> {
    let (
        Some(agents),
        ClientControl::Steer {
            agent,
            resume_agent,
            ..
        },
    ) = (&state.agents, command)
    else {
        return Ok(());
    };
    if agent.is_none() && resume_agent.is_none() {
        return Ok(());
    }
    let offered = match agents.offered_agents(owner).await {
        Ok(offered) => offered,
        Err(source) => return Err(SessionsHttpError::AgentCatalog(source)),
    };
    if agent.is_some() {
        *agent = admitted_agent(&offered, agent.take())?;
    }
    *resume_agent = admitted_resume_agent(&offered, resume_agent.take())?;
    Ok(())
}

fn admitted_resume_agent(
    offered: &[AgentEntry],
    agent: Option<AgentName>,
) -> Result<Option<AgentName>, SessionsHttpError> {
    match agent {
        Some(agent) if agent.as_str() != PLAN_AGENT => admitted_agent(offered, Some(agent)),
        _ => Ok(None),
    }
}

fn admitted_agent(
    offered: &[AgentEntry],
    agent: Option<AgentName>,
) -> Result<Option<AgentName>, SessionsHttpError> {
    let Some(agent) = agent else {
        let default = offered.iter().find(|entry| entry.is_default);
        return Ok(default.map(|entry| entry.name.clone()));
    };
    if agent.as_str() == PLAN_AGENT || offered.iter().any(|entry| entry.name == agent) {
        return Ok(Some(agent));
    }
    Err(SessionsHttpError::AgentNotAvailable(agent))
}

pub(super) async fn modes(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let surface = surface_query(&pairs)?;
    let report = state.remote.as_ref().map_or_else(
        || {
            mode_report(
                surface,
                &InstanceModePolicy::every_mode(),
                ModeAvailability::Unavailable {
                    reason: ModeUnavailable::NoSandboxBackend,
                },
            )
        },
        |handler| handler.modes(surface),
    );
    Ok(Json(report))
}
