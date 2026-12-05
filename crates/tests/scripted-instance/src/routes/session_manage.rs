//! What a caller changes on a session's record: its title, whether it is
//! archived, and deleting it. A live session (running, holding a call, or a
//! `Remote` one still idle) is not deleted: the answer is 409.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use systemprompt_models::sessions::{
    ExecutionMode, RenameSessionRequest, SessionState, SessionSummary, SetSessionArchivedRequest,
};

use super::{refuse_as, session, unscripted};
use crate::state::{Admitted, InstanceState, lock};

const SESSION: &str = "session";
const SESSION_LIVE: &str = "session_live";

fn change(
    state: &InstanceState,
    admitted: &Admitted,
    context_id: &str,
    apply: impl FnOnce(&mut SessionSummary),
) -> Response {
    let mut mobile = lock(&state.mobile);
    let Some(held) = mobile.sessions.get_mut(context_id) else {
        drop(mobile);
        return unscripted(state, admitted, SESSION, context_id);
    };
    apply(&mut held.script.summary);
    let summary = held.script.summary.clone();
    drop(mobile);
    Json(summary).into_response()
}

pub(crate) async fn rename(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(context_id): Path<String>,
    Json(request): Json<RenameSessionRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    change(&state, &admitted, &context_id, |summary| {
        summary.title = request.title;
    })
}

pub(crate) async fn archive(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(context_id): Path<String>,
    Json(request): Json<SetSessionArchivedRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    change(&state, &admitted, &context_id, |summary| {
        summary.archived = request.archived;
    })
}

fn live(summary: &SessionSummary) -> bool {
    match summary.state {
        SessionState::Running | SessionState::AwaitingApproval | SessionState::Released => true,
        SessionState::Idle => summary.mode == ExecutionMode::Remote,
        SessionState::Offline
        | SessionState::Completed
        | SessionState::Failed
        | SessionState::Cancelled => false,
    }
}

pub(crate) async fn remove(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(context_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let Some(held) = mobile.sessions.get(&context_id) else {
        drop(mobile);
        return unscripted(&state, &admitted, SESSION, &context_id);
    };
    if live(&held.script.summary) {
        drop(mobile);
        return refuse_as(
            StatusCode::CONFLICT,
            Some(SESSION_LIVE),
            "the session is live; cancel it before deleting it",
        );
    }
    mobile.sessions.remove(&context_id);
    drop(mobile);
    StatusCode::NO_CONTENT.into_response()
}
