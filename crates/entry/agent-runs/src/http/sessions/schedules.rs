//! `/api/v1/sessions/schedules`: the caller's schedules.
//!
//! `GET /schedules` pages them oldest first and `POST /schedules` creates
//! one. `GET`, `PUT` and `DELETE /schedules/{schedule_id}` read (with its
//! prompt), replace and remove one; `PUT /schedules/{schedule_id}/pause` pauses
//! or resumes it and `POST /schedules/{schedule_id}/run` fires it now, which
//! starts a `Remote` session and is refused as any `Remote` start is. A
//! schedule another user owns is 404, as an unknown one is. Reading is refused
//! to a remote role, and every change to any credential bound to a purpose.
//! On a host that withholds the schedule service every route answers 404.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_agent_runs::ScheduleService;
use systemprompt_agent_runs::remote::SessionGrants;
use systemprompt_identifiers::ScheduledJobId;
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ScheduleListQuery, SetSchedulePausedRequest, UpdateScheduleRequest,
};

use super::SessionsState;
use super::caller::{a_person, not_a_role};
use super::error::SessionsHttpError;

fn served(state: &SessionsState) -> Result<&ScheduleService, SessionsHttpError> {
    state
        .schedules
        .as_ref()
        .ok_or(SessionsHttpError::SchedulesAbsent)
}

pub(super) async fn list(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Query(query): Query<ScheduleListQuery>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let page = served(&state)?.list(req_ctx.user_id(), &query).await?;
    Ok(Json(page))
}

pub(super) async fn create(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Json(body): Json<CreateScheduleRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "create a schedule")?;
    let created = served(&state)?.create(req_ctx.user_id(), &body).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

pub(super) async fn get_schedule(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(schedule_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let id = ScheduledJobId::try_new(schedule_id)?;
    let schedule = served(&state)?.detail(req_ctx.user_id(), &id).await?;
    Ok(Json(schedule))
}

pub(super) async fn update(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(schedule_id): Path<String>,
    Json(body): Json<UpdateScheduleRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "edit a schedule")?;
    let id = ScheduledJobId::try_new(schedule_id)?;
    let schedule = served(&state)?
        .update(req_ctx.user_id(), &id, &body)
        .await?;
    Ok(Json(schedule))
}

pub(super) async fn delete(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(schedule_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "delete a schedule")?;
    let id = ScheduledJobId::try_new(schedule_id)?;
    served(&state)?.delete(req_ctx.user_id(), &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn set_paused(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(schedule_id): Path<String>,
    Json(body): Json<SetSchedulePausedRequest>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "pause or resume a schedule")?;
    let id = ScheduledJobId::try_new(schedule_id)?;
    let schedule = served(&state)?
        .set_paused(req_ctx.user_id(), &id, body.paused)
        .await?;
    Ok(Json(schedule))
}

pub(super) async fn run_now(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(schedule_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    a_person(&req_ctx, "fire a schedule")?;
    let id = ScheduledJobId::try_new(schedule_id)?;
    let started = served(&state)?
        .run_now(
            req_ctx.user_id(),
            &id,
            SessionGrants::Checked(state.decider.clone()),
        )
        .await?;
    Ok(Json(started))
}
