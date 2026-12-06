//! The bridge credential exchange `identity-http` serves under
//! `/v1/gateway/auth/bridge/*`: PAT, session-code and device-link exchanges,
//! the bridge's OAuth-client provisioning and the capability list.
//!
//! [`bridge_auth_routes`] is the member's gateway declaration at the
//! own-prefixes claim, under the five `/auth/bridge/*` prefixes the
//! reservation table gives `identity-http`: each handler verifies the
//! credential it is presented (handler-verified by the gateway credential),
//! every route draws on the shared `bridge_auth` rate scope with the bearer
//! window, and the set is mounted only while the gateway operations are
//! provided. The kernel places the role gate inside the limiter and the
//! gateway access log outside it.
//!
//! [`BridgeAuthState`] is resolved from the `identity-http` route state: the
//! request authenticator, the signing keys and OAuth repositories conferred
//! on `identity-http`, the users member's sign-in sessions, the member's own
//! API-key service and the host's identity configuration view, analytics
//! extractor and user provider. Bridge tokens are minted through the one
//! signing-keys seed the identity routes already hold.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod auth;
pub mod device_link;

use std::sync::Arc;

use axum::http::Method;
use systemprompt_extension::router::{
    ApiHttpError, BodyLimit, GatewayPath, GatewayRouteDecl, RouteCondition, RouteLimits, RouteSet,
    RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, HandlerVerifier, MissingDependency, RateLimit, Resolved,
    RouteGroup, SharedRateScope,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::DynRequestAuthenticator;
use systemprompt_models::execution::ContextExtractionError;
use systemprompt_oauth::OauthError;
use systemprompt_oauth::repository::{OAuthRepositories, OAuthRepository};
use systemprompt_oauth_issuance::surface::IdentityConfigView;
use systemprompt_security::keys::SigningKeys;
use systemprompt_traits::{AnalyticsProvider, DynSignInSessions, UserProvider};
use systemprompt_users::{ApiKeyService, UserError};

use super::{IdentityHttpHost, IdentityHttpRepositories, api_key_service};

const BRIDGE_AUTH: RouteSpec = RouteSpec::new(
    AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::BridgeAuth).with_bearer_window(),
        body: BodyLimit::Default,
    },
);

/// What every bridge credential-exchange handler reads.
#[derive(Clone)]
pub struct BridgeAuthState {
    pub authenticator: DynRequestAuthenticator,
    pub keys: SigningKeys,
    pub oauth: OAuthRepository,
    pub sessions: DynSignInSessions,
    pub users: Arc<dyn UserProvider>,
    pub api_keys: Arc<ApiKeyService>,
    pub analytics: Arc<dyn AnalyticsProvider>,
    pub config: Arc<IdentityConfigView>,
}

impl std::fmt::Debug for BridgeAuthState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeAuthState").finish_non_exhaustive()
    }
}

impl FromState for BridgeAuthState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let host = r.get::<Arc<IdentityHttpHost>>()?;
        let own = r.get::<Arc<IdentityHttpRepositories>>()?;
        Ok(Self {
            authenticator: r.get()?,
            keys: r.get()?,
            oauth: r.get::<Arc<OAuthRepositories>>()?.oauth.clone(),
            sessions: r.get()?,
            users: Arc::clone(&host.users),
            api_keys: api_key_service(&host, &own),
            analytics: Arc::clone(&host.analytics),
            config: Arc::clone(&host.config),
        })
    }
}

#[must_use]
pub fn bridge_auth_routes() -> GatewayRouteDecl {
    let at = ApiPaths::gateway_relative;
    GatewayRouteDecl::new(
        RouteSet::gateway::<BridgeAuthState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
            .when(RouteCondition::GatewayOperations)
            .route(
                Method::POST,
                at(ApiPaths::BRIDGE_AUTH_PAT),
                auth::pat,
                BRIDGE_AUTH,
            )
            .route(
                Method::POST,
                at(ApiPaths::BRIDGE_AUTH_SESSION),
                auth::session,
                BRIDGE_AUTH,
            )
            .route(
                Method::POST,
                at(ApiPaths::BRIDGE_AUTH_SESSION_PAT),
                device_link::session_pat,
                BRIDGE_AUTH,
            )
            .route(
                Method::POST,
                at(ApiPaths::BRIDGE_AUTH_OAUTH_CLIENT),
                auth::provision_oauth_client,
                BRIDGE_AUTH,
            )
            .route(
                Method::GET,
                at(ApiPaths::BRIDGE_AUTH_CAPABILITIES),
                auth::capabilities,
                BRIDGE_AUTH,
            )
            .build(),
    )
    .verified_by_handler()
}

pub(crate) fn users_error(err: UserError) -> ApiHttpError {
    ApiHttpError::from(ApiError::from(err))
}

pub(crate) fn oauth_error(err: OauthError) -> ApiHttpError {
    ApiHttpError::from(ApiError::from(err))
}

pub(crate) fn credential_error(err: ContextExtractionError) -> ApiHttpError {
    ApiHttpError::from(ApiError::from(err))
}
