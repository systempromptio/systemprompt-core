//! `/api/v1/sessions` and `/api/v1/approvals`: the caller's sessions in every
//! mode, their resumable stream and control, and the held calls the caller
//! answers.
//!
//! Every route is the caller's own. A session another user owns is 404, as
//! an unknown one is, and so is a held call of another user's session. A
//! remote role's credential reaches none of these routes, and no agent
//! credential decides, controls or starts (`caller`). The
//! session service is the only source of what a client is served, and it
//! serves only the redacted projection of the log.
//!
//! Both bases are reserved to this member ([`ApiBase::Sessions`],
//! [`ApiBase::Approvals`]). `/api/v1/sessions` is one mount:
//! [`session_routes`] assembles its route set from parts, one function per
//! concern, each taking the builder and adding its routes. Remote start,
//! modes and schedules are added as further parts of that one set, with
//! whatever they need held on [`SessionsState`]; a second route set at the
//! same base is never mounted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod approvals;
mod caller;
mod error;
mod handlers;
mod query;
mod remote;
mod stream;

use axum::http::Method;
use systemprompt_agent_runs::sessions::SessionEventNotifier;
use systemprompt_agent_runs::{ApprovalService, RemoteRunHandler, SessionService};
use systemprompt_database::DbPool;
use systemprompt_extension::RouteGroup;
use systemprompt_extension::prelude::*;
use systemprompt_extension::router::{ApiBase, BasePath, RouteSet, RouteSetBuilder};

use super::USER;

/// Route-set state of the session and approval routes.
#[derive(Clone)]
pub struct SessionsState {
    pub(crate) sessions: SessionService,
    pub(crate) approvals: ApprovalService,
    pub(crate) notifier: SessionEventNotifier,
    pub(crate) remote: Option<RemoteRunHandler>,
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
            remote: r.optional::<RemoteRunHandler>(),
        })
    }
}

const SESSIONS_BASE: BasePath = BasePath::Api(ApiBase::Sessions);
const APPROVALS_BASE: BasePath = BasePath::Api(ApiBase::Approvals);

type SessionsBuilder = RouteSetBuilder<SessionsState>;

#[must_use]
pub fn session_routes() -> RouteSet {
    let set = RouteSet::at::<SessionsState>(SESSIONS_BASE, RouteGroup::Agent);
    remote_routes(record_routes(set)).build()
}

fn remote_routes(set: SessionsBuilder) -> SessionsBuilder {
    set.route(Method::POST, "/remote", remote::start_remote, USER)
        .route(Method::GET, "/modes", remote::modes, USER)
}

fn record_routes(set: SessionsBuilder) -> SessionsBuilder {
    set.route(Method::GET, "/", handlers::list_sessions, USER)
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
}

#[must_use]
pub fn approval_routes() -> RouteSet {
    RouteSet::at::<SessionsState>(APPROVALS_BASE, RouteGroup::Agent)
        .route(Method::GET, "/", approvals::list_pending, USER)
        .route(Method::GET, "/{call_id}", approvals::get_approval, USER)
        .route(Method::POST, "/{call_id}/decision", approvals::decide, USER)
        .build()
}
