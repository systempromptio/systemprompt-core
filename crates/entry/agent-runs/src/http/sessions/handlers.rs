//! The JSON handlers of `/api/v1/sessions`: the list, one session, control,
//! and what its owner changes on its record (title, archive, delete).
//!
//! Control for a released `Remote` session reaches no role: a message
//! re-launches the session with that text as its next turn, a cancel ends
//! it, and any other command is refused, since nothing waits for it. A
//! message or cancel that finds the session live again (another message
//! re-launched it first) is sent to the live session, and one that finds it
//! released again is re-launched or ends it; after `CONTROL_ATTEMPTS` such
//! rounds it is refused, never answered `202` unplaced.
//!
//! A steer is keyed by its client's `message_id`, which makes its record
//! idempotent, not the person's intent: a steer whose id the session's log
//! already holds is never recorded again. When a role took it (a
//! `RUN_FINISHED` closes its turn or a later one) or its turn is in flight,
//! the answer is `202` and nothing else happens; when its launch failed
//! before a role took it, the session is re-launched for that recorded
//! message under the re-launch gate and the answer is `202`. Every accepted
//! steer is answered with its id. A steer that names an agent, or a
//! `resume_agent`, is held to the caller's agent catalogue as a start is, and
//! refused 403 `agent_not_available` when the catalogue does not offer it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_agent_runs::RemoteStartError;
use systemprompt_agent_runs::remote::{Relaunch, RemoteRunHandler, SessionGrants};
use systemprompt_agent_runs::sessions::{ControlDelivery, MessageStanding};
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::{
    ClientControl, ControlAccepted, ControlSendRequest, RenameSessionRequest,
    SetSessionArchivedRequest,
};

use super::SessionsState;
use super::caller::{a_person, not_a_role};
use super::error::SessionsHttpError;
use super::query::list_query;
use super::remote::vet_steer_agent;

const CONTROL_ATTEMPTS: usize = 3;

pub(super) async fn list_sessions(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Query(pairs): Query<Vec<(String, String)>>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let query = list_query(&pairs)?;
    let page = state.sessions.list(req_ctx.user_id(), &query).await?;
    Ok(Json(page))
}

pub(super) async fn get_session(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let context_id = ContextId::try_new(context_id)?;
    let detail = state
        .sessions
        .detail(req_ctx.user_id(), &context_id)
        .await?;
    Ok(Json(detail))
}

pub(super) async fn get_references(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let context_id = ContextId::try_new(context_id)?;
    let references = state
        .sessions
        .references(req_ctx.user_id(), &context_id)
        .await?;
    Ok(Json(references))
}

pub(super) async fn send_control(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
    Json(mut body): Json<ControlSendRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "send a control command")?;
    vet_steer_agent(&state, req_ctx.user_id(), &mut body.command).await?;
    let context_id = ContextId::try_new(context_id)?;
    let owner = req_ctx.user_id();
    let accepted = Json(ControlAccepted {
        message_id: match &body.command {
            ClientControl::Steer { message_id, .. } => Some(message_id.clone()),
            _ => None,
        },
    });
    if let ClientControl::Steer {
        message_id,
        context,
        activate,
        agent,
        resume_agent,
        ..
    } = &body.command
    {
        match state
            .sessions
            .message_standing(owner, &context_id, message_id)
            .await?
        {
            MessageStanding::Absent => {},
            MessageStanding::Taken => return Ok((StatusCode::ACCEPTED, accepted)),
            MessageStanding::Waiting { text } => {
                let message = Relaunch {
                    message_id: message_id.clone(),
                    text,
                    context: context.clone(),
                    activate: activate.clone(),
                    agent: agent.clone(),
                    resume_agent: resume_agent.clone(),
                    grants: SessionGrants::Checked(state.decider.clone()),
                    held: true,
                };
                remote_handler(&state)?
                    .relaunch(owner, &context_id, message)
                    .await?;
                return Ok((StatusCode::ACCEPTED, accepted));
            },
        }
    }
    for _ in 0..CONTROL_ATTEMPTS {
        let delivery = state
            .sessions
            .send_control(owner, &context_id, body.command.clone())
            .await?;
        if delivery != ControlDelivery::Released
            || released_control(&state, owner, &context_id, body.command.clone()).await?
        {
            return Ok((StatusCode::ACCEPTED, accepted));
        }
    }
    Err(RemoteStartError::NotRunning.into())
}

async fn released_control(
    state: &SessionsState,
    owner: &UserId,
    context_id: &ContextId,
    command: ClientControl,
) -> Result<bool, SessionsHttpError> {
    let handler = remote_handler(state)?;
    let placed = match command {
        ClientControl::Steer {
            message_id,
            text,
            context,
            activate,
            agent,
            resume_agent,
        } => {
            let message = Relaunch {
                message_id,
                text,
                context,
                activate,
                agent,
                resume_agent,
                grants: SessionGrants::Checked(state.decider.clone()),
                held: false,
            };
            handler.relaunch(owner, context_id, message).await?
        },
        ClientControl::Cancel => handler.cancel_released(context_id).await?,
        ClientControl::Answer { .. }
        | ClientControl::Permit { .. }
        | ClientControl::Desk { .. } => {
            return Err(RemoteStartError::NotRunning.into());
        },
    };
    Ok(placed)
}

fn remote_handler(state: &SessionsState) -> Result<&RemoteRunHandler, RemoteStartError> {
    state
        .remote
        .as_ref()
        .ok_or(RemoteStartError::RuntimeUnavailable)
}

pub(super) async fn rename_session(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
    Json(body): Json<RenameSessionRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "rename a session")?;
    let context_id = ContextId::try_new(context_id)?;
    let summary = state
        .sessions
        .rename(req_ctx.user_id(), &context_id, &body.title)
        .await?;
    Ok(Json(summary))
}

pub(super) async fn set_session_archived(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
    Json(body): Json<SetSessionArchivedRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "archive or restore a session")?;
    let context_id = ContextId::try_new(context_id)?;
    let summary = state
        .sessions
        .set_archived(req_ctx.user_id(), &context_id, body.archived)
        .await?;
    Ok(Json(summary))
}

pub(super) async fn delete_session(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "delete a session")?;
    let context_id = ContextId::try_new(context_id)?;
    state
        .sessions
        .delete(req_ctx.user_id(), &context_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
