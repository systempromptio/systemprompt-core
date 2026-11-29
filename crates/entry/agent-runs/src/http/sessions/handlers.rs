//! The JSON handlers of `/api/v1/sessions`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_identifiers::ContextId;
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::ControlSendRequest;

use super::SessionsState;
use super::caller::{a_person, not_a_role};
use super::error::SessionsHttpError;
use super::query::list_query;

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
    state
        .sessions
        .send_control(req_ctx.user_id(), &context_id, body.command)
        .await?;
    Ok(StatusCode::ACCEPTED)
}
