//! `GET /api/v1/sessions/{context_id}/connections`: the state of the MCP
//! connections a session's agent reaches, as its role last reported them.
//!
//! The route is the owner's, as one session's record is: another user's
//! session reads 404, as an unknown one does, and a remote role's credential
//! is refused. The state is the latest connections event in the session's
//! own log (the instance writes it from the role's `status` line); a session
//! whose role reported none reads an empty list.
//!
//! No repository call reads the latest custom event by name, so the log is
//! read forward in pages of `PAGE` events, at most `MAX_PAGES` of them
//! (the first 10,000 events): a status reported later than that is not
//! seen, and the latest one before it is served.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_identifiers::ContextId;
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::SessionConnections;

use super::SessionsState;
use super::caller::not_a_role;
use super::error::SessionsHttpError;

const PAGE: i64 = 500;
const MAX_PAGES: usize = 20;

pub(super) async fn get_connections(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<SessionsState>,
    Path(context_id): Path<String>,
) -> Result<impl IntoResponse, SessionsHttpError> {
    not_a_role(&req_ctx)?;
    let context_id = ContextId::try_new(context_id)?;
    state.sessions.owned(req_ctx.user_id(), &context_id).await?;
    let mut latest = SessionConnections::default();
    let mut after = None;
    for _ in 0..MAX_PAGES {
        let page = state
            .sessions
            .client_events_after(&context_id, after, PAGE)
            .await?;
        for event in &page {
            if let Some(connections) = SessionConnections::of_event(event.event.as_agui()) {
                latest = connections;
            }
        }
        match page.last() {
            Some(last) if i64::try_from(page.len()).unwrap_or(i64::MAX) >= PAGE => {
                after = Some(last.seq);
            },
            Some(_) | None => break,
        }
    }
    Ok(Json(latest))
}
