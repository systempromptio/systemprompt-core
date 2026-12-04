//! `/api/v1/agent-runs`: queue, read, cancel and observe headless runs.
//!
//! A caller queues a [`RunRequest`](systemprompt_agent_runs::RunRequest)
//! under an origin an admitted member declared (`RunOrigins`) with an
//! idempotency key; the origin's claim
//! loop executes it. Every route is scoped to the caller: a run another user
//! queued is 404. The server owns
//! the run's filesystem: the request's `workspace` is replaced with the run
//! layout's, and a request naming server paths (`add_dirs`, `plugin_dirs`)
//! or a stdio MCP server is refused.
//!
//! The same member contributes `/api/v1/sessions` and `/api/v1/approvals`
//! ([`sessions`]): the session record in every mode and the held calls a
//! person answers.
//!
//! [`AgentRunsApiExtension`](crate::extension::AgentRunsApiExtension)
//! contributes the route set; the API server mounts it with the user gate
//! and the `agent_runs` rate limit without naming this crate.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod error;
mod handlers;
pub mod sessions;
mod stream;

use std::sync::Arc;

use axum::http::Method;
use systemprompt_agent_runs::notify::RunEventNotifier;
use systemprompt_agent_runs::{AgentRunRepository, AgentRunnerConfig, ApprovalDecider, RunOrigins};
use systemprompt_config::paths::AppPaths;
use systemprompt_database::DbPool;
use systemprompt_extension::RouteGroup;
use systemprompt_extension::prelude::*;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, GatewayRouteDecl, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_manifest::Config;

/// Route-set state, resolved once when the routes are mounted.
///
/// It holds the run repository, the admitted run origins, the run layouts and
/// the one event notifier. The layouts are the member's own provide, built
/// from the configuration and the storage paths; the state reads no host
/// seed.
#[derive(Clone)]
pub struct AgentRunsState {
    pub(crate) runs: AgentRunRepository,
    pub(crate) origins: Arc<RunOrigins>,
    pub(crate) layouts: Arc<AgentRunnerConfig>,
    pub(crate) notifier: RunEventNotifier,
}

impl std::fmt::Debug for AgentRunsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentRunsState")
            .field("runs_root", &self.layouts.runs_root)
            .field("origins", &self.origins.names())
            .finish_non_exhaustive()
    }
}

impl AgentRunsState {
    #[must_use]
    pub const fn runs(&self) -> &AgentRunRepository {
        &self.runs
    }
}

impl FromState for AgentRunsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let db = r.get::<DbPool>()?;
        Ok(Self {
            runs: r.get::<AgentRunRepository>()?,
            origins: r.get::<Arc<RunOrigins>>()?,
            notifier: RunEventNotifier::spawn(r.tasks(), db.notifications()),
            layouts: r.get::<Arc<AgentRunnerConfig>>()?,
        })
    }
}

const LIMITS: RouteLimits = RouteLimits {
    rate: RateLimit::new("agent_runs", RateBudget::Tasks),
    body: BodyLimit::Default,
};
pub(crate) const USER: RouteSpec = RouteSpec::new(AuthzPolicy::user(), ContextKind::User, LIMITS);

#[must_use]
pub fn routes() -> RouteSet {
    RouteSet::at::<AgentRunsState>(BasePath::Api(ApiBase::AgentRuns), RouteGroup::Agent)
        .route(Method::POST, "/", handlers::enqueue, USER)
        .route(Method::GET, "/{id}", handlers::get_run, USER)
        .route(Method::POST, "/{id}/cancel", handlers::cancel, USER)
        .route(Method::GET, "/{id}/events", handlers::list_events, USER)
        .route(
            Method::GET,
            "/{id}/events/stream",
            stream::events_stream,
            USER,
        )
        .route(Method::GET, "/{id}/outputs", handlers::list_outputs, USER)
        .route(
            Method::GET,
            "/{id}/outputs/{*path}",
            handlers::read_output,
            USER,
        )
        .build()
}

pub(crate) fn contribute(c: &mut Contributions<'_>) {
    c.requires::<AgentRunRepository>()
        .provide(
            |r: &Resolved<'_>| -> Result<Arc<AgentRunnerConfig>, ProvideError> {
                let config = r.get::<Arc<Config>>()?;
                let paths = r.get::<Arc<AppPaths>>()?;
                Ok(Arc::new(AgentRunnerConfig::new(
                    &config.api_internal_url,
                    &config.jwt_issuer,
                    paths.storage().data(),
                )))
            },
        )
        .provide_sealed_after_host_seeds(ApprovalDecider::provide)
        .routes(routes())
        .routes(sessions::session_routes())
        .routes(sessions::approval_routes())
        .gateway_route(GatewayRouteDecl {
            limits: sessions::BRIDGE_SESSION_LIMITS,
            router: sessions::bridge_session_routes(),
        });
}
