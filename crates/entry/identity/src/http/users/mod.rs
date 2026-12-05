//! Self-service user account routes scoped to the authenticated caller.
//!
//! Hosts the `/me` endpoints, including session revocation in [`sessions`],
//! which acts through the users member's sign-in session view conferred on
//! `identity-http`. [`sessions_routes`] is the route set the member
//! contributes at `/api/v1/core/users`: the user gate, a user request context
//! and the `oauth_auth` rate scope, in the content-and-misc role group.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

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
use systemprompt_traits::DynSignInSessions;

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
}

impl std::fmt::Debug for SessionsState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionsState").finish_non_exhaustive()
    }
}

impl FromState for SessionsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            sessions: r.get::<DynSignInSessions>()?,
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
        Method::POST,
        "/me/sessions/revoke_all",
        sessions::revoke_all_mine,
        SESSIONS,
    )
    .build()
}
