//! The OAuth route state and the plain OAuth routers.
//!
//! Every OAuth handler reads [`OAuthRouteState`]: the OAuth state, the
//! [`IdentityConfigView`] (no OAuth handler reads the whole runtime
//! configuration) and, on the public routes, the JWKS cache. The member's
//! route sets are in [`super::routes`]; [`public_router`] and the two routers
//! beside it serve the same routes over the same state without the kernel's
//! protection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{clients, endpoints, health, webauthn};
use std::sync::Arc;

use axum::Router;
use axum::extract::FromRef;
use axum::routing::{get, post};
use systemprompt_extension::{FromState, MissingDependency, Resolved};
use systemprompt_oauth::OAuthState;
use systemprompt_oauth_issuance::JwksCache;
use systemprompt_oauth_issuance::surface::IdentityConfigView;

use crate::http::{IdentityHttpHost, oauth_state};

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
        Self::clone(&state.config)
    }
}

impl FromRef<OAuthRouteState> for Arc<JwksCache> {
    fn from_ref(state: &OAuthRouteState) -> Self {
        Self::clone(&state.jwks)
    }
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
