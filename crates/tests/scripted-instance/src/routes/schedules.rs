//! The caller's schedules: list, create, read, edit, delete, pause or resume,
//! and fire now, which starts a `Remote` session. A read returns the prompt
//! a create or an edit stored; a schedule the script seeded has an empty one.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::Utc;
use systemprompt_identifiers::ScheduledJobId;
use systemprompt_models::sessions::{
    CreateScheduleRequest, ExecutionMode, RemoteIsolation, ScheduleDetail, ScheduleListQuery,
    SchedulePage, SchedulePauseReason, ScheduleState, ScheduleSummary, SetSchedulePausedRequest,
    StartRemoteSessionResponse, UpdateScheduleRequest,
};

use super::{refuse, session, sessions, unscripted};
use crate::state::{Admitted, InstanceState, lock};

const SCHEDULE: &str = "schedule";
const DEFAULT_PAGE: u32 = 50;

/// The caller's schedules, oldest first, paged as the session list is: the
/// cursor is the offset of the next page.
pub(crate) async fn list(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(query): Query<ScheduleListQuery>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let offset = match query.cursor.as_deref().map(str::parse::<usize>) {
        None => 0,
        Some(Ok(offset)) => offset,
        Some(Err(_bad)) => return refuse(StatusCode::BAD_REQUEST, "the cursor is not this list's"),
    };
    let limit = usize::try_from(query.limit.unwrap_or(DEFAULT_PAGE).max(1)).unwrap_or(usize::MAX);
    let mut all: Vec<ScheduleSummary> = lock(&state.mobile).schedules.values().cloned().collect();
    all.sort_by(|a, b| {
        a.created_at
            .cmp(&b.created_at)
            .then_with(|| a.id.as_str().cmp(b.id.as_str()))
    });
    let total = all.len();
    let schedules: Vec<ScheduleSummary> = all.into_iter().skip(offset).take(limit).collect();
    let next = offset.saturating_add(schedules.len());
    Json(SchedulePage {
        schedules,
        next_cursor: (next < total).then(|| next.to_string()),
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
        consecutive_failures: 0,
        created_at: Utc::now(),
    };
    let mut mobile = lock(&state.mobile);
    mobile
        .schedule_prompts
        .insert(summary.id.clone(), request.prompt);
    mobile.schedules.insert(summary.id.clone(), summary.clone());
    drop(mobile);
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
    let key = ScheduledJobId::new(id.clone());
    let held = {
        let mobile = lock(&state.mobile);
        mobile
            .schedules
            .get(&key)
            .cloned()
            .map(|summary| ScheduleDetail {
                summary,
                prompt: mobile
                    .schedule_prompts
                    .get(&key)
                    .cloned()
                    .unwrap_or_default(),
            })
    };
    held.map_or_else(
        || unscripted(&state, &admitted, SCHEDULE, &id),
        |detail| Json(detail).into_response(),
    )
}

pub(crate) async fn update(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(request): Json<UpdateScheduleRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let key = ScheduledJobId::new(id.clone());
    let mut mobile = lock(&state.mobile);
    let Some(summary) = mobile.schedules.get_mut(&key) else {
        drop(mobile);
        return unscripted(&state, &admitted, SCHEDULE, &id);
    };
    summary.name = request.name;
    summary.agent = request.agent;
    summary.workspace = request.workspace;
    summary.cadence = request.cadence;
    let summary = summary.clone();
    mobile.schedule_prompts.insert(key, request.prompt);
    drop(mobile);
    Json(summary).into_response()
}

pub(crate) async fn remove(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let key = ScheduledJobId::new(id.clone());
    let removed = {
        let mut mobile = lock(&state.mobile);
        mobile.schedule_prompts.remove(&key);
        mobile.schedules.remove(&key)
    };
    match removed {
        Some(_) => StatusCode::NO_CONTENT.into_response(),
        None => unscripted(&state, &admitted, SCHEDULE, &id),
    }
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
