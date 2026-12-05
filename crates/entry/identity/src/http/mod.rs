//! The identity HTTP surface.
//!
//! The OAuth 2.0 / OIDC endpoints ([`oauth`]), browser-redirect SSO
//! ([`sso`]), the caller's own session revocation ([`users`]), admin API-key
//! management (`admin_keys`) and the bridge credential exchange ([`bridge`]).
//!
//! The `identity-http` member contributes the OAuth, SSO, session and
//! passkey-link routes as route sets ([`oauth::public_routes`] and the sets
//! beside it, [`sso::sso_routes`], [`users::sessions_routes`] and
//! [`passkey_page_routes`]). [`IdentityHttpSurface`] builds the routers the
//! API still mounts with its own layering: the OAuth discovery documents, the
//! admin API-key routes and the bridge credential exchange.
//!
//! Every route reads, scoped to `identity-http`: the token authority and the
//! signing keys (both host seeds conferred on `identity-http`, the issuer),
//! the users member's sign-in session view (conferred), the oauth member's
//! repositories (sealed, conferred on `identity-http`), the open
//! subject-provider set and MCP registry, and the member's own sealed
//! [`IdentityHttpRepositories`] and [`IdentityHttpHost`]. Without an MCP
//! registry an authorization request naming a `resource` is refused with
//! `invalid_target`; it never falls back to the client's registered scopes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod admin_keys;
pub mod bridge;
pub mod oauth;
pub mod sso;
pub mod users;

use std::sync::Arc;

use axum::http::Method;
use systemprompt_extension::router::{
    BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_governance::authz::SubjectProviderSet;
use systemprompt_models::auth::TokenAuthority;
use systemprompt_models::modules::ApiPaths;
use systemprompt_oauth::repository::OAuthRepositories;
use systemprompt_oauth::services::WebAuthnService;
use systemprompt_oauth::{OAuthSigning, OAuthState};
use systemprompt_oauth_issuance::contract::SsoProviders;
use systemprompt_oauth_issuance::surface::{
    IdentityConfigView, IdentityRoutes, IdentitySurface, IdentitySurfaceError,
};
use systemprompt_security::keys::SigningKeys;
use systemprompt_traits::{
    AnalyticsProvider, DynSignInSessions, McpRegistryProvider, UserProvider,
};
use systemprompt_users::{ApiKeyLifetime, ApiKeyService, UserRepository};

use admin_keys::ApiKeysState;
use oauth::discovery::DiscoveryState;

const PASSKEY_PAGE: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("oauth_public", RateBudget::OauthPublic),
        body: BodyLimit::Default,
    },
);

/// The repositories the identity routes read that no other member provides,
/// built once in the `identity-http` member's provide.
#[derive(Debug, Clone)]
pub struct IdentityHttpRepositories {
    pub users: Arc<UserRepository>,
}

/// The process handles the identity routes read that the route-scoped
/// resolution does not serve, copied by the member's provide.
///
/// The identity configuration view, the analytics extractor, the user
/// provider and the SSO providers the `identity` member built.
#[derive(Clone)]
pub struct IdentityHttpHost {
    pub config: Arc<IdentityConfigView>,
    pub analytics: Arc<dyn AnalyticsProvider>,
    pub users: Arc<dyn UserProvider>,
    pub sso: Arc<SsoProviders>,
}

impl std::fmt::Debug for IdentityHttpHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentityHttpHost")
            .field("sso", &self.sso)
            .finish_non_exhaustive()
    }
}

pub(crate) fn oauth_state(
    r: &Resolved<'_>,
    host: &IdentityHttpHost,
) -> Result<OAuthState, MissingDependency> {
    let oauth_repositories = r.get::<Arc<OAuthRepositories>>()?;
    let mut oauth_state = OAuthState::new(
        oauth_repositories.oauth.clone(),
        Arc::clone(&host.analytics),
        r.get::<DynSignInSessions>()?,
        Arc::clone(&host.users),
        OAuthSigning {
            keys: r.get::<SigningKeys>()?,
            authority: r.get::<Arc<dyn TokenAuthority>>()?,
        },
    );
    if let Some(registry) = r.optional::<Arc<dyn McpRegistryProvider>>() {
        oauth_state = oauth_state.with_mcp_registry(registry);
    } else {
        tracing::info!("No MCP registry; authorization requests naming a resource are refused");
    }
    match WebAuthnService::new(
        &host.config.api_external_url,
        &host.config.sitename,
        oauth_repositories.oauth.clone(),
        Arc::clone(&host.users),
    ) {
        Ok(service) => oauth_state = oauth_state.with_webauthn(Arc::new(service)),
        Err(e) => {
            tracing::warn!(error = %e, "WebAuthn is not configured; passkey routes will refuse");
        },
    }
    Ok(oauth_state)
}

/// Router-scoped state of the passkey-link page, which reads none.
#[derive(Debug, Clone, Copy)]
pub struct PasskeyPageState;

impl FromState for PasskeyPageState {
    fn from_state(_r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self)
    }
}

#[must_use]
pub fn passkey_page_routes() -> RouteSet {
    RouteSet::at::<PasskeyPageState>(BasePath::Web(WebBase::Root), RouteGroup::Oauth)
        .route(
            Method::GET,
            ApiPaths::AUTH_LINK_PASSKEY,
            oauth::webauthn::link::link_passkey_page,
            PASSKEY_PAGE,
        )
        .build()
}

/// The `identity-http` member's [`IdentitySurface`].
#[derive(Debug, Clone, Copy, Default)]
pub struct IdentityHttpSurface;

impl IdentitySurface for IdentityHttpSurface {
    fn build(&self, r: &Resolved<'_>) -> Result<IdentityRoutes, IdentitySurfaceError> {
        let host = r.get::<Arc<IdentityHttpHost>>()?;
        let own = r.get::<Arc<IdentityHttpRepositories>>()?;
        let keys = r.get::<SigningKeys>()?;
        let discovery = DiscoveryState::from_config(
            &host.config,
            &keys,
            r.optional::<Arc<dyn McpRegistryProvider>>(),
        );
        let api_keys = Arc::new(ApiKeyService::new(
            Arc::clone(&own.users),
            ApiKeyLifetime::from_max_days(host.config.api_key_max_lifetime_days),
        ));
        let bridge_auth = bridge::router(&bridge::BridgeAuthState {
            authenticator: r.get()?,
            keys,
            oauth: r.get::<Arc<OAuthRepositories>>()?.oauth.clone(),
            sessions: r.get::<DynSignInSessions>()?,
            users: Arc::clone(&host.users),
            api_keys: Arc::clone(&api_keys),
            analytics: Arc::clone(&host.analytics),
            config: Arc::clone(&host.config),
        });
        Ok(IdentityRoutes {
            wellknown: oauth::wellknown_routes(discovery),
            api_keys: admin_keys::router(ApiKeysState {
                keys: api_keys,
                users: Arc::clone(&own.users),
                subjects: r.get::<Arc<SubjectProviderSet>>()?,
                issuable: host.config.api_key_issuable_purposes.clone(),
            }),
            bridge_auth,
        })
    }
}
