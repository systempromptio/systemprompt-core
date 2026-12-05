//! Core OAuth route assembly.
//!
//! The `identity-http` member contributes three route sets at
//! `/api/v1/core/oauth`, each in the OAuth role group.
//!
//! [`public_routes`] is public with a public request context under the
//! `oauth_public` rate scope. [`authenticated_routes`] is behind the user gate
//! with a user request context under `oauth_auth`, and selects the
//! `RefuseFileManagedClientWrites` protection layer: while the `identity`
//! config plane is file-managed, client-management writes (`POST`/`PUT`/
//! `DELETE` under `/clients`) are refused with 409. [`revocation_routes`]
//! serves `/revoke` behind the user gate with the `UserUi` context, so a
//! `person_ui` client can sign its own grant out; it is the one OAuth route
//! that admits a person's UI session.
//!
//! Every handler reads [`OAuthRouteState`]: the OAuth state, the
//! [`IdentityConfigView`] (no OAuth handler reads the whole runtime
//! configuration) and, on the public routes, the JWKS cache. The plain routers
//! ([`public_router`] and the two beside it) serve the same routes over the
//! same state without the kernel's protection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{client, clients, endpoints, health, webauthn};
use std::sync::Arc;

use axum::Router;
use axum::extract::FromRef;
use axum::http::Method;
use axum::routing::{get, post};
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, ProtectionLayer, RateBudget, RateLimit,
    Resolved, RouteGroup,
};
use systemprompt_oauth::OAuthState;
use systemprompt_oauth_issuance::JwksCache;
use systemprompt_oauth_issuance::surface::IdentityConfigView;

use crate::http::{IdentityHttpHost, oauth_state};

const OAUTH_PUBLIC: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("oauth_public", RateBudget::OauthPublic),
        body: BodyLimit::Default,
    },
);

const OAUTH_USER: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::new("oauth_auth", RateBudget::OauthAuth),
        body: BodyLimit::Default,
    },
);

const OAUTH_REVOKE: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::UserUi,
    RouteLimits {
        rate: RateLimit::new("oauth_auth", RateBudget::OauthAuth),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the OAuth routes.
#[derive(Clone)]
pub struct OAuthRouteState {
    pub oauth: OAuthState,
    pub config: Arc<IdentityConfigView>,
    pub jwks: Arc<JwksCache>,
}

impl OAuthRouteState {
    #[must_use]
    pub fn new(oauth: OAuthState, config: Arc<IdentityConfigView>) -> Self {
        Self {
            oauth,
            config,
            jwks: Arc::new(JwksCache::new()),
        }
    }
}

impl std::fmt::Debug for OAuthRouteState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OAuthRouteState")
            .field("oauth", &self.oauth)
            .finish_non_exhaustive()
    }
}

impl FromState for OAuthRouteState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let host = r.get::<Arc<IdentityHttpHost>>()?;
        Ok(Self::new(oauth_state(r, &host)?, Arc::clone(&host.config)))
    }
}

impl FromRef<OAuthRouteState> for OAuthState {
    fn from_ref(state: &OAuthRouteState) -> Self {
        state.oauth.clone()
    }
}

impl FromRef<OAuthRouteState> for Arc<IdentityConfigView> {
    fn from_ref(state: &OAuthRouteState) -> Self {
        Arc::clone(&state.config)
    }
}

impl FromRef<OAuthRouteState> for Arc<JwksCache> {
    fn from_ref(state: &OAuthRouteState) -> Self {
        Arc::clone(&state.jwks)
    }
}

#[must_use]
pub fn public_routes() -> RouteSet {
    RouteSet::at::<OAuthRouteState>(BasePath::Api(ApiBase::Oauth), RouteGroup::Oauth)
        .route(
            Method::GET,
            "/health",
            health::handle_health_api,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/session",
            endpoints::anonymous::generate_anonymous_token,
            OAUTH_PUBLIC,
        )
        .route(
            Method::GET,
            "/webauthn/complete",
            endpoints::webauthn_complete::handle_webauthn_complete,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/token",
            endpoints::token::handle_token,
            OAUTH_PUBLIC,
        )
        .route(
            Method::GET,
            "/authorize",
            endpoints::authorize::handle_authorize_get,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/authorize",
            endpoints::authorize::handle_authorize_post,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/webauthn/register/start",
            webauthn::register::start_register,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/webauthn/register/finish",
            webauthn::register::finish_register,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/webauthn/auth/start",
            webauthn::authenticate::start_auth,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/webauthn/auth/finish",
            webauthn::authenticate::finish_auth,
            OAUTH_PUBLIC,
        )
        .route(
            Method::GET,
            "/webauthn/link/start",
            webauthn::link::start_link,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/webauthn/link/finish",
            webauthn::link::finish_link,
            OAUTH_PUBLIC,
        )
        .route(
            Method::POST,
            "/register",
            endpoints::register::register_client,
            OAUTH_PUBLIC,
        )
        .route(
            Method::GET,
            "/register/{client_id}",
            endpoints::client_config::get_client_configuration,
            OAUTH_PUBLIC,
        )
        .route(
            Method::PUT,
            "/register/{client_id}",
            endpoints::client_config::update_client_configuration,
            OAUTH_PUBLIC,
        )
        .route(
            Method::DELETE,
            "/register/{client_id}",
            endpoints::client_config::delete_client_configuration,
            OAUTH_PUBLIC,
        )
        .build()
}

#[must_use]
pub fn authenticated_routes() -> RouteSet {
    RouteSet::at::<OAuthRouteState>(BasePath::Api(ApiBase::Oauth), RouteGroup::Oauth)
        .layer(ProtectionLayer::RefuseFileManagedClientWrites)
        .route(
            Method::GET,
            "/clients",
            client::list::list_clients,
            OAUTH_USER,
        )
        .route(
            Method::POST,
            "/clients",
            client::create::create_client,
            OAUTH_USER,
        )
        .route(
            Method::GET,
            "/clients/{client_id}",
            client::get::get_client,
            OAUTH_USER,
        )
        .route(
            Method::PUT,
            "/clients/{client_id}",
            client::update::update_client,
            OAUTH_USER,
        )
        .route(
            Method::DELETE,
            "/clients/{client_id}",
            client::delete::delete_client,
            OAUTH_USER,
        )
        .route(
            Method::POST,
            "/introspect",
            endpoints::introspect::handle_introspect,
            OAUTH_USER,
        )
        .route(
            Method::POST,
            "/logout",
            endpoints::logout::handle_logout,
            OAUTH_USER,
        )
        .route(
            Method::GET,
            "/userinfo",
            endpoints::userinfo::handle_userinfo,
            OAUTH_USER,
        )
        .build()
}

#[must_use]
pub fn revocation_routes() -> RouteSet {
    RouteSet::at::<OAuthRouteState>(BasePath::Api(ApiBase::Oauth), RouteGroup::Oauth)
        .route(
            Method::POST,
            "/revoke",
            endpoints::revoke::handle_revoke,
            OAUTH_REVOKE,
        )
        .build()
}

pub fn router() -> Router<OAuthRouteState> {
    Router::new()
        .merge(public_router())
        .merge(authenticated_router())
        .merge(revocation_router())
}

pub fn public_router() -> Router<OAuthRouteState> {
    Router::new()
        .route("/health", get(health::handle_health_api))
        .route(
            "/session",
            post(endpoints::anonymous::generate_anonymous_token),
        )
        .route(
            "/webauthn/complete",
            get(endpoints::webauthn_complete::handle_webauthn_complete),
        )
        .route("/token", post(endpoints::token::handle_token))
        .route(
            "/authorize",
            get(endpoints::authorize::handle_authorize_get)
                .post(endpoints::authorize::handle_authorize_post),
        )
        .route(
            "/webauthn/register/start",
            post(webauthn::register::start_register),
        )
        .route(
            "/webauthn/register/finish",
            post(webauthn::register::finish_register),
        )
        .route(
            "/webauthn/auth/start",
            post(webauthn::authenticate::start_auth),
        )
        .route(
            "/webauthn/auth/finish",
            post(webauthn::authenticate::finish_auth),
        )
        .route("/webauthn/link/start", get(webauthn::link::start_link))
        .route("/webauthn/link/finish", post(webauthn::link::finish_link))
        .route("/register", post(endpoints::register::register_client))
        .route(
            "/register/{client_id}",
            get(endpoints::client_config::get_client_configuration)
                .put(endpoints::client_config::update_client_configuration)
                .delete(endpoints::client_config::delete_client_configuration),
        )
}

pub fn authenticated_router() -> Router<OAuthRouteState> {
    Router::new()
        .nest("/clients", clients::router())
        .route(
            "/introspect",
            post(endpoints::introspect::handle_introspect),
        )
        .route("/logout", post(endpoints::logout::handle_logout))
        .route("/userinfo", get(endpoints::userinfo::handle_userinfo))
}

pub fn revocation_router() -> Router<OAuthRouteState> {
    Router::new().route("/revoke", post(endpoints::revoke::handle_revoke))
}
