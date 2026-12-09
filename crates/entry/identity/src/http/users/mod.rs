//! Self-service user account routes scoped to the authenticated caller.
//!
//! Hosts the `/me` endpoints: the caller's own sign-in sessions in
//! [`sessions`] (listed through the users member's user service, ended one at a
//! time or all at once through the sign-in session view conferred on
//! `identity-http`), the caller's own enrolled devices in [`devices`] and the
//! caller's own approval default in [`approval_default`] and default agent in
//! [`default_agent`]. The
//! subject of every route is the authenticated caller; no route takes a user
//! id, and an id the caller does not own answers as an unknown one does.
//! [`sessions_routes`] is the route set the member
//! contributes at `/api/v1/core/users`: the user gate, a user request context
//! and the `oauth_auth` rate scope, in the content-and-misc role group.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod approval_default;
pub mod default_agent;
pub mod devices;
pub mod sessions;

use axum::extract::FromRef;
use axum::http::Method;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_traits::{AgentRegistryProvider, DynSignInSessions};
use systemprompt_users::{DeviceCertService, UserService};

use super::IdentityHttpRepositories;

const SESSIONS: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::new("oauth_auth", RateBudget::OauthAuth),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the self-service session routes.
#[derive(Clone)]
pub struct SessionsState {
    pub sessions: DynSignInSessions,
    pub users: UserService,
    pub devices: DeviceCertService,
    pub agents: Option<std::sync::Arc<dyn AgentRegistryProvider>>,
}

impl std::fmt::Debug for SessionsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionsState").finish_non_exhaustive()
    }
}

impl FromState for SessionsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let own = r.get::<std::sync::Arc<IdentityHttpRepositories>>()?;
        Ok(Self {
            sessions: r.get::<DynSignInSessions>()?,
            users: UserService::new(std::sync::Arc::clone(&own.users)),
            devices: DeviceCertService::new(std::sync::Arc::clone(&own.users)),
            agents: r.optional::<std::sync::Arc<dyn AgentRegistryProvider>>(),
        })
    }
}

impl FromRef<SessionsState> for DynSignInSessions {
    fn from_ref(state: &SessionsState) -> Self {
        std::sync::Arc::clone(&state.sessions)
    }
}

#[must_use]
pub fn sessions_routes() -> RouteSet {
    RouteSet::at::<SessionsState>(
        BasePath::Api(ApiBase::CoreUsers),
        RouteGroup::ContentAndMisc,
    )
    .route(
        Method::GET,
        "/me/approval-default",
        approval_default::get_mine,
        SESSIONS,
    )
    .route(
        Method::PUT,
        "/me/approval-default",
        approval_default::set_mine,
        SESSIONS,
    )
    .route(
        Method::GET,
        "/me/default-agent",
        default_agent::get_mine,
        SESSIONS,
    )
    .route(
        Method::PUT,
        "/me/default-agent",
        default_agent::set_mine,
        SESSIONS,
    )
    .route(
        Method::DELETE,
        "/me/default-agent",
        default_agent::clear_mine,
        SESSIONS,
    )
    .route(Method::GET, "/me/devices", devices::list_mine, SESSIONS)
    .route(
        Method::DELETE,
        "/me/devices/{id}",
        devices::remove_mine,
        SESSIONS,
    )
    .route(Method::GET, "/me/sessions", sessions::list_mine, SESSIONS)
    .route(
        Method::POST,
        "/me/sessions/revoke_all",
        sessions::revoke_all_mine,
        SESSIONS,
    )
    .route(
        Method::DELETE,
        "/me/sessions/{id}",
        sessions::end_mine,
        SESSIONS,
    )
    .build()
}
