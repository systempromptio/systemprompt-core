//! `/api/v1/sessions` and `/api/v1/approvals`: the caller's sessions and
//! the held calls the caller answers.
//!
//! The sessions are served in every mode, with their resumable stream and
//! control. A caller also names, archives and deletes a session of theirs.
//!
//! A session's connections (`connections`) are the MCP connection state its
//! role last reported.
//!
//! Every route is the caller's own. A session another user owns is 404, as
//! an unknown one is, and so is a held call of another user's session. A
//! remote role's credential reaches none of these routes, and no agent
//! credential decides, controls or starts (`caller`). The
//! session service is the only source of what a client is served, and it
//! serves only the redacted projection of the log. The held calls are read
//! and decided through the [`ApprovalDecider`] this member provides once the
//! host has sealed its governance watch, so every allow is checked against
//! governance and no route state exists without it.
//!
//! [`bridge_session_routes`] is the device's side at `/v1/bridge/sessions`,
//! a gateway route set behind the bridge credential: the upload of a local
//! session's log, the read of its engine changes, the index of the device's
//! own sessions, the control queued for the device, and its acknowledgement
//! (`device`). Only a principal that names a
//! verified device reaches them.
//!
//! Both bases are reserved to this member ([`ApiBase::Sessions`],
//! [`ApiBase::Approvals`]). `/api/v1/sessions` is one mount:
//! [`session_routes`] assembles its route set from parts, one function per
//! concern, each taking the builder and adding its routes: the record,
//! remote start and modes, and the caller's schedules (`schedules`), with
//! whatever they need held on [`SessionsState`]; a second route set at the
//! same base is never mounted. A schedule path is static, so it is matched
//! before the `{context_id}` capture beside it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod approvals;
mod caller;
mod connections;
mod device;
mod error;
mod handlers;
mod query;
mod remote;
mod schedules;
mod stream;

use axum::http::Method;
use systemprompt_agent_runs::sessions::SessionEventNotifier;
use systemprompt_agent_runs::{ApprovalDecider, RemoteRunHandler, ScheduleService, SessionService};
use systemprompt_database::DbPool;
use systemprompt_extension::prelude::*;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, DynAgentCatalog, GatewayPath, RouteLimits, RouteSet,
    RouteSetBuilder, RouteSpec,
};
use systemprompt_extension::{HandlerVerifier, RouteGroup};
use systemprompt_models::modules::ApiPaths;

use super::USER;

/// Route-set state of the session and approval routes.
#[derive(Clone)]
pub struct SessionsState {
    pub(crate) sessions: SessionService,
    pub(crate) decider: ApprovalDecider,
    pub(crate) notifier: SessionEventNotifier,
    pub(crate) remote: Option<RemoteRunHandler>,
    pub(crate) schedules: Option<ScheduleService>,
    pub(crate) agents: Option<DynAgentCatalog>,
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
            decider: r.get::<ApprovalDecider>()?,
            notifier: SessionEventNotifier::spawn(r.tasks(), db.notifications()),
            remote: r.optional::<RemoteRunHandler>(),
            schedules: r.optional::<ScheduleService>(),
            agents: r.optional::<DynAgentCatalog>(),
        })
    }
}

pub const BRIDGE_SESSION_LIMITS: RouteLimits = RouteLimits {
    rate: RateLimit::new("bridge_sessions", RateBudget::Tasks).with_bearer_window(),
    body: BodyLimit::Default,
};
const DEVICE: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
    ContextKind::HandlerResolved,
    BRIDGE_SESSION_LIMITS,
);

const SESSIONS_BASE: BasePath = BasePath::Api(ApiBase::Sessions);
const APPROVALS_BASE: BasePath = BasePath::Api(ApiBase::Approvals);

type SessionsBuilder = RouteSetBuilder<SessionsState>;

#[must_use]
pub fn session_routes() -> RouteSet {
    let set = RouteSet::at::<SessionsState>(SESSIONS_BASE, RouteGroup::Agent);
    schedule_routes(remote_routes(record_routes(set))).build()
}

fn schedule_routes(set: SessionsBuilder) -> SessionsBuilder {
    set.route(Method::GET, "/schedules", schedules::list, USER)
        .route(Method::POST, "/schedules", schedules::create, USER)
        .route(
            Method::GET,
            "/schedules/{schedule_id}",
            schedules::get_schedule,
            USER,
        )
        .route(
            Method::PUT,
            "/schedules/{schedule_id}",
            schedules::update,
            USER,
        )
        .route(
            Method::DELETE,
            "/schedules/{schedule_id}",
            schedules::delete,
            USER,
        )
        .route(
            Method::PUT,
            "/schedules/{schedule_id}/pause",
            schedules::set_paused,
            USER,
        )
        .route(
            Method::POST,
            "/schedules/{schedule_id}/run",
            schedules::run_now,
            USER,
        )
}

fn remote_routes(set: SessionsBuilder) -> SessionsBuilder {
    set.route(Method::POST, "/remote", remote::start_remote, USER)
        .route(Method::GET, "/modes", remote::modes, USER)
}

fn record_routes(set: SessionsBuilder) -> SessionsBuilder {
    set.route(Method::GET, "/", handlers::list_sessions, USER)
        .route(Method::GET, "/{context_id}", handlers::get_session, USER)
        .route(
            Method::DELETE,
            "/{context_id}",
            handlers::delete_session,
            USER,
        )
        .route(
            Method::PUT,
            "/{context_id}/title",
            handlers::rename_session,
            USER,
        )
        .route(
            Method::PUT,
            "/{context_id}/archive",
            handlers::set_session_archived,
            USER,
        )
        .route(
            Method::GET,
            "/{context_id}/stream",
            stream::session_stream,
            USER,
        )
        .route(
            Method::GET,
            "/{context_id}/references",
            handlers::get_references,
            USER,
        )
        .route(
            Method::GET,
            "/{context_id}/connections",
            connections::get_connections,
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
pub fn bridge_session_routes() -> RouteSet {
    let at = ApiPaths::gateway_relative;
    RouteSet::gateway::<SessionsState>(GatewayPath::BridgeSessions, RouteGroup::Gateway)
        .route(
            Method::POST,
            at(ApiPaths::BRIDGE_SESSION_EVENTS_ROUTE),
            device::ingest,
            DEVICE,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_SESSION_ENGINE_ROUTE),
            device::engine_changes,
            DEVICE,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_SESSION_ENGINE_INDEX),
            device::engine_index,
            DEVICE,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_SESSION_CONTROL),
            device::controls,
            DEVICE,
        )
        .route(
            Method::POST,
            at(ApiPaths::BRIDGE_SESSION_CONTROL_ACK),
            device::acknowledge,
            DEVICE,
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
