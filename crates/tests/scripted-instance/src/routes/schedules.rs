//! The caller's schedules: list, create, read, pause or resume, and fire
//! now, which starts a `Remote` session.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::Utc;
use systemprompt_identifiers::ScheduledJobId;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ExecutionMode, RemoteIsolation, SchedulePage, SchedulePauseReason,
    ScheduleState, ScheduleSummary, SetSchedulePausedRequest, StartRemoteSessionResponse,
};

use super::{session, sessions, unscripted};
use crate::state::{Admitted, InstanceState, lock};

const SCHEDULE: &str = "schedule";

pub(crate) async fn list(State(state): State<Arc<InstanceState>>, headers: HeaderMap) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let schedules: Vec<ScheduleSummary> = lock(&state.mobile).schedules.values().cloned().collect();
    Json(SchedulePage {
        schedules,
        next_cursor: None,
    })
    .into_response()
}

pub(crate) async fn create(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<CreateScheduleRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let summary = ScheduleSummary {
        id: ScheduledJobId::generate(),
        name: request.name,
        agent: request.agent,
        workspace: request.workspace,
        cadence: request.cadence,
        state: ScheduleState::Active,
        next_fire_at: None,
        last_fired_at: None,
        created_at: Utc::now(),
    };
    lock(&state.mobile)
        .schedules
        .insert(summary.id.clone(), summary.clone());
    (StatusCode::CREATED, Json(summary)).into_response()
}

pub(crate) async fn one(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let held = lock(&state.mobile)
        .schedules
        .get(&ScheduledJobId::new(id.clone()))
        .cloned();
    held.map_or_else(
        || unscripted(&state, &admitted, SCHEDULE, &id),
        |summary| Json(summary).into_response(),
    )
}

pub(crate) async fn pause(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(request): Json<SetSchedulePausedRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let Some(summary) = mobile.schedules.get_mut(&ScheduledJobId::new(id.clone())) else {
        drop(mobile);
        return unscripted(&state, &admitted, SCHEDULE, &id);
    };
    summary.state = if request.paused {
        ScheduleState::Paused {
            reason: SchedulePauseReason::ByOwner,
        }
    } else {
        ScheduleState::Active
    };
    let summary = summary.clone();
    drop(mobile);
    Json(summary).into_response()
}

pub(crate) async fn run(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let fired = {
        let mut mobile = lock(&state.mobile);
        let Some(summary) = mobile.schedules.get_mut(&ScheduledJobId::new(id.clone())) else {
            drop(mobile);
            return unscripted(&state, &admitted, SCHEDULE, &id);
        };
        summary.last_fired_at = Some(Utc::now());
        (summary.agent.clone(), summary.name.clone())
    };
    let (agent, name) = fired;
    let context_id = sessions::start(&state, agent, name);
    Json(StartRemoteSessionResponse {
        context_id,
        mode: ExecutionMode::Remote,
        isolation: RemoteIsolation::Sandbox,
    })
    .into_response()
}
