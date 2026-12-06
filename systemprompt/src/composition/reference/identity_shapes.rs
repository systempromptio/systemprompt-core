//! The `identity-http` member's route shapes.
//!
//! At `/api/v1/core/oauth`: the public routes under `oauth_public`, the
//! user routes under `oauth_auth` and `/revoke`, the one OAuth route that
//! admits a person's UI session. At `/api/v1/core/sso` the public SSO routes
//! under `sso`, at `/api/v1/core/users` the caller's session revocation, at
//! `/api/v1/admin/api-keys` the admin key routes under the shared `admin`
//! rate scope, at the web root the passkey-link page and, in the well-known
//! group, the JWKS and the two app association documents, each pinned with
//! its own public rate scope, the OAuth and OIDC metadata documents (both
//! slash forms, GET and OPTIONS) pinned public and unthrottled, and at the
//! own-prefixes gateway claim the bridge credential exchange, handler-verified
//! by the gateway credential under the shared `bridge_auth` scope with the
//! bearer window.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{Method, PrivilegedShape, RoutePin};
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, GatewayPath, RouteLimits, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, RateBudget, RateLimit, RouteGroup, SharedRateScope,
};
use systemprompt_models::modules::ApiPaths;

use super::core_id::CoreId;
use super::parts::{limits, shape};

const PASSKEY_PAGE_ROUTES: &[RoutePin] = &[(Method::GET, ApiPaths::AUTH_LINK_PASSKEY)];
const JWKS_ROUTES: &[RoutePin] = &[(Method::GET, ApiPaths::WELLKNOWN_JWKS)];
const APPLE_ROUTES: &[RoutePin] = &[(Method::GET, ApiPaths::WELLKNOWN_APPLE_APP_SITE_ASSOCIATION)];
const ANDROID_ROUTES: &[RoutePin] = &[(Method::GET, ApiPaths::WELLKNOWN_ASSETLINKS)];
pub(crate) const OAUTH_METADATA_ROUTES: &[RoutePin] = &[
    (Method::GET, ApiPaths::WELLKNOWN_OAUTH_SERVER),
    (Method::OPTIONS, ApiPaths::WELLKNOWN_OAUTH_SERVER),
    (Method::GET, ApiPaths::WELLKNOWN_OAUTH_SERVER_SLASHED),
    (Method::OPTIONS, ApiPaths::WELLKNOWN_OAUTH_SERVER_SLASHED),
    (Method::GET, ApiPaths::WELLKNOWN_OPENID_CONFIG),
    (Method::OPTIONS, ApiPaths::WELLKNOWN_OPENID_CONFIG),
    (Method::GET, ApiPaths::WELLKNOWN_OPENID_CONFIG_SLASHED),
    (Method::OPTIONS, ApiPaths::WELLKNOWN_OPENID_CONFIG_SLASHED),
    (Method::GET, ApiPaths::WELLKNOWN_OAUTH_PROTECTED),
    (Method::OPTIONS, ApiPaths::WELLKNOWN_OAUTH_PROTECTED),
    (Method::GET, ApiPaths::WELLKNOWN_OAUTH_PROTECTED_SLASHED),
    (Method::OPTIONS, ApiPaths::WELLKNOWN_OAUTH_PROTECTED_SLASHED),
    (Method::GET, ApiPaths::WELLKNOWN_OAUTH_PROTECTED_ROUTE),
    (Method::OPTIONS, ApiPaths::WELLKNOWN_OAUTH_PROTECTED_ROUTE),
];

const fn wellknown(rate: RateLimit, routes: &'static [RoutePin]) -> PrivilegedShape {
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: BaseRef::Path(BasePath::Web(WebBase::Root)),
        group: RouteGroup::WellKnown,
        allowance: Allowance::Plain,
        shape: shape(AuthzPolicy::public(), ContextKind::Public, limits(rate)),
        routes: Some(routes),
    }
}

const OAUTH_BASE: BaseRef = BaseRef::Path(BasePath::Api(ApiBase::Oauth));
const OAUTH_PUBLIC: RouteLimits = limits(RateLimit::new("oauth_public", RateBudget::OauthPublic));
const OAUTH_AUTH: RouteLimits = limits(RateLimit::new("oauth_auth", RateBudget::OauthAuth));

pub(super) const SHAPES: &[PrivilegedShape] = &[
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: OAUTH_BASE,
        group: RouteGroup::Oauth,
        allowance: Allowance::ReservedPrefix,
        shape: shape(AuthzPolicy::public(), ContextKind::Public, OAUTH_PUBLIC),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: OAUTH_BASE,
        group: RouteGroup::Oauth,
        allowance: Allowance::ReservedPrefix,
        shape: shape(AuthzPolicy::user(), ContextKind::User, OAUTH_AUTH),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: OAUTH_BASE,
        group: RouteGroup::Oauth,
        allowance: Allowance::UiSession,
        shape: shape(AuthzPolicy::user(), ContextKind::UserUi, OAUTH_AUTH),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::Sso)),
        group: RouteGroup::Oauth,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::new("sso", RateBudget::OauthPublic)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::CoreUsers)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(AuthzPolicy::user(), ContextKind::User, OAUTH_AUTH),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::AdminApiKeys)),
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::admin(),
            ContextKind::User,
            limits(RateLimit::shared(SharedRateScope::Admin)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: BaseRef::Path(BasePath::Web(WebBase::Root)),
        group: RouteGroup::Oauth,
        allowance: Allowance::Plain,
        shape: shape(AuthzPolicy::public(), ContextKind::Public, OAUTH_PUBLIC),
        routes: Some(PASSKEY_PAGE_ROUTES),
    },
    wellknown(
        RateLimit::new("wellknown_jwks", RateBudget::PerSecond(2)),
        JWKS_ROUTES,
    ),
    wellknown(
        RateLimit::new(
            "wellknown_apple_app_site_association",
            RateBudget::PerSecond(5),
        ),
        APPLE_ROUTES,
    ),
    wellknown(
        RateLimit::new("wellknown_assetlinks", RateBudget::PerSecond(5)),
        ANDROID_ROUTES,
    ),
    wellknown(RateLimit::unthrottled(), OAUTH_METADATA_ROUTES),
    PrivilegedShape {
        owner: CoreId::IdentityHttp.id(),
        base: BaseRef::Gateway(GatewayPath::OwnPrefixes),
        group: RouteGroup::Gateway,
        allowance: Allowance::GatewayRoute,
        shape: shape(
            AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
            ContextKind::HandlerResolved,
            limits(RateLimit::shared(SharedRateScope::BridgeAuth).with_bearer_window()),
        ),
        routes: None,
    },
];
