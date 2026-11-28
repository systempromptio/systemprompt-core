//! `/api/v1/sessions` and `/api/v1/approvals`: the caller's sessions in every
//! mode, their resumable stream and control, and the held calls the caller
//! answers.
//!
//! Every route is the caller's own. A session another user owns is 404, as
//! an unknown one is; a held call of another user's session is 403. The
//! session service is the only source of what a client is served, and it
//! serves only the redacted projection of the log.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod approvals;
mod error;
mod handlers;
mod query;
mod stream;

use axum::http::Method;
use systemprompt_agent_runs::sessions::SessionEventNotifier;
use systemprompt_agent_runs::{ApprovalService, SessionService};
use systemprompt_database::DbPool;
use systemprompt_extension::RouteGroup;
use systemprompt_extension::prelude::*;
use systemprompt_extension::router::{ApiBase, BasePath, RouteSet};
use systemprompt_models::modules::ApiPaths;

use super::USER;

/// Route-set state of the session and approval routes.
#[derive(Clone)]
pub struct SessionsState {
    pub(crate) sessions: SessionService,
    pub(crate) approvals: ApprovalService,
    pub(crate) notifier: SessionEventNotifier,
}

impl std::fmt::Debug for SessionsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionsState").finish_non_exhaustive()
    }
}

impl FromState for SessionsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let db = r.get::<DbPool>()?;
        Ok(Self {
            sessions: r.get::<SessionService>()?,
            approvals: r.get::<ApprovalService>()?,
            notifier: SessionEventNotifier::spawn(r.tasks(), db.notifications()),
        })
    }
}

const SESSIONS_BASE: BasePath = BasePath::Api(ApiBase::Extension(ApiPaths::SESSIONS));
const APPROVALS_BASE: BasePath = BasePath::Api(ApiBase::Extension(ApiPaths::APPROVALS));

#[must_use]
pub fn session_routes() -> RouteSet {
    RouteSet::at::<SessionsState>(SESSIONS_BASE, RouteGroup::Agent)
        .route(Method::GET, "/", handlers::list_sessions, USER)
        .route(Method::GET, "/{context_id}", handlers::get_session, USER)
        .route(
            Method::GET,
            "/{context_id}/stream",
            stream::session_stream,
            USER,
        )
        .route(
            Method::POST,
            "/{context_id}/control",
            handlers::send_control,
            USER,
        )
        .build()
}

#[must_use]
pub fn approval_routes() -> RouteSet {
    RouteSet::at::<SessionsState>(APPROVALS_BASE, RouteGroup::Agent)
        .route(Method::GET, "/", approvals::list_pending, USER)
        .route(Method::GET, "/{call_id}", approvals::get_approval, USER)
        .route(Method::POST, "/{call_id}/decision", approvals::decide, USER)
        .build()
}
