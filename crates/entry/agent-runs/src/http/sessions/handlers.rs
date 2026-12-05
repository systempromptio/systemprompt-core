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
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_agent_runs::RemoteStartError;
use systemprompt_agent_runs::remote::{Relaunch, SessionGrants};
use systemprompt_agent_runs::sessions::ControlDelivery;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::{
    ClientControl, ControlSendRequest, RenameSessionRequest, SetSessionArchivedRequest,
};

use super::SessionsState;
use super::caller::{a_person, not_a_role};
use super::error::SessionsHttpError;
use super::query::list_query;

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

pub(super) async fn send_control(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
    Json(body): Json<ControlSendRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "send a control command")?;
    let context_id = ContextId::try_new(context_id)?;
    let owner = req_ctx.user_id();
    for _ in 0..CONTROL_ATTEMPTS {
        let delivery = state
            .sessions
            .send_control(owner, &context_id, body.command.clone())
            .await?;
        if delivery != ControlDelivery::Released
            || released_control(&state, owner, &context_id, body.command.clone()).await?
        {
            return Ok(StatusCode::ACCEPTED);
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
    let handler = state
        .remote
        .as_ref()
        .ok_or(RemoteStartError::RuntimeUnavailable)?;
    let placed = match command {
        ClientControl::Steer { text, context } => {
            let message = Relaunch {
                text,
                context,
                grants: SessionGrants::Checked(state.decider.clone()),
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
