//! The caller's own sign-in sessions: list the live ones, end one, end all.
//!
//! A session row carries its id, start, last activity, expiry, the user agent
//! it was opened from and whether it is the session the request itself rides
//! on; no token material is read or serialised. Ending a session that is not
//! the caller's, already ended or unknown answers the same 404; ending the
//! current session is allowed. A session can be ended only when it appears
//! in the caller's own live list (the same predicate the listing uses), and
//! that ownership check must stay: the revoke write is keyed on the session
//! id alone.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::Serialize;
use systemprompt_extension::router::ApiHttpError;
use systemprompt_identifiers::{SessionId, UserId};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_traits::DynSignInSessions;
use systemprompt_users::UserSession;

use super::SessionsState;

const SESSION_NOT_FOUND: &str = "Session not found";

#[derive(Debug, Clone, Copy, Serialize)]
pub struct RevokeAllResponse {
    pub revoked: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MySession {
    pub id: SessionId,
    pub created_at: Option<DateTime<Utc>>,
    pub last_active_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub user_agent: Option<String>,
    pub current: bool,
}

fn is_live(session: &UserSession, now: DateTime<Utc>) -> bool {
    session.revoked_at.is_none()
        && session.ended_at.is_none()
        && session.expires_at.is_some_and(|expires| expires > now)
}

fn my_session(session: UserSession, current: &SessionId) -> MySession {
    MySession {
        current: session.session_id == *current,
        id: session.session_id,
        created_at: session.started_at,
        last_active_at: session.last_activity_at,
        expires_at: session.expires_at,
        user_agent: session.user_agent,
    }
}

pub async fn list_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
) -> Result<Json<Vec<MySession>>, ApiHttpError> {
    let sessions = match state.users.list_active_sessions(req_ctx.user_id()).await {
        Ok(value) => value,
        Err(e) => return Err(ApiError::internal("Failed to list sessions", e).into()),
    };
    let now = Utc::now();
    let current = req_ctx.session_id();
    Ok(Json(
        sessions
            .into_iter()
            .filter(|session| is_live(session, now))
            .map(|session| my_session(session, current))
            .collect(),
    ))
}

pub async fn end_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiHttpError> {
    let Ok(session_id) = SessionId::try_new(id) else {
        return Err(ApiHttpError::not_found(SESSION_NOT_FOUND));
    };
    let caller: &UserId = req_ctx.user_id();
    let owned = match state.users.list_active_sessions(caller).await {
        Ok(value) => value,
        Err(e) => return Err(ApiError::internal("Failed to read session", e).into()),
    };
    let now = Utc::now();
    let listed = owned
        .iter()
        .any(|session| session.session_id == session_id && is_live(session, now));
    if !listed {
        return Err(ApiHttpError::not_found(SESSION_NOT_FOUND));
    }
    match state.sessions.revoke_session(&session_id).await {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(e) => Err(ApiError::internal("Failed to end session", e).into()),
    }
}

pub async fn revoke_all_mine(
    Extension(req_ctx): Extension<RequestContext>,
    State(sessions): State<DynSignInSessions>,
) -> Result<Json<RevokeAllResponse>, ApiHttpError> {
    let user_id = &req_ctx.auth.actor.user_id;
    match sessions.revoke_all_sessions_for_user(user_id).await {
        Ok(count) => Ok(Json(RevokeAllResponse { revoked: count })),
        Err(e) => Err(ApiError::internal("Failed to revoke sessions", e).into()),
    }
}
