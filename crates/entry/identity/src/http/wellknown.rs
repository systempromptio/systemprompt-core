//! The well-known key and app association documents `identity-http` serves.
//!
//! At the web root: `/.well-known/jwks.json` (the active token key and, during
//! a rotation overlap, the retired key until it expires) and the two app
//! association documents, `/.well-known/apple-app-site-association` and
//! `/.well-known/assetlinks.json`, by which the instance's domain vouches for
//! its iOS and Android apps.
//!
//! Every route is public with the public context and its own per-caller rate
//! scope ([`wellknown_document_routes`]). The JWKS document reads the signing
//! keys conferred on `identity-http`. Each association document is a pure
//! function of the instance's declared
//! [`VouchedApps`](systemprompt_models::association::VouchedApps), read from
//! the services view on every request: no part of the request reaches it, the
//! vendor's verifier fetches it with no credential, and it is cacheable because
//! it changes only when configuration does. An instance that declares no app of
//! a vendor serves no document of that vendor and answers 404.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::State;
use axum::http::{Method, header};
use axum::response::IntoResponse;
use systemprompt_extension::router::{
    ApiHttpError, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_manifest::services::{ServicesConfig, ServicesView};
use systemprompt_models::api::ApiError;
use systemprompt_models::association::{AppleAppSiteAssociation, AssetLinks};
use systemprompt_models::modules::ApiPaths;
use systemprompt_security::keys::SigningKeys;

pub const ASSOCIATION_CACHE_CONTROL: &str = "public, max-age=3600";

const fn public(rate: RateLimit) -> RouteSpec {
    RouteSpec::new(
        AuthzPolicy::public(),
        ContextKind::Public,
        RouteLimits {
            rate,
            body: BodyLimit::Default,
        },
    )
}

const JWKS: RouteSpec = public(RateLimit::new("wellknown_jwks", RateBudget::PerSecond(2)));

const APPLE: RouteSpec = public(RateLimit::new(
    "wellknown_apple_app_site_association",
    RateBudget::PerSecond(5),
));

const ANDROID: RouteSpec = public(RateLimit::new(
    "wellknown_assetlinks",
    RateBudget::PerSecond(5),
));

/// What the well-known documents read: the signing keys and the services view.
#[derive(Clone)]
pub struct WellKnownState {
    pub keys: SigningKeys,
    pub services: ServicesView,
}

impl std::fmt::Debug for WellKnownState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WellKnownState").finish_non_exhaustive()
    }
}

impl FromState for WellKnownState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            keys: r.get()?,
            services: r.get()?,
        })
    }
}

#[must_use]
pub fn wellknown_document_routes() -> RouteSet {
    RouteSet::at::<WellKnownState>(BasePath::Web(WebBase::Root), RouteGroup::WellKnown)
        .route(Method::GET, ApiPaths::WELLKNOWN_JWKS, jwks, JWKS)
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_APPLE_APP_SITE_ASSOCIATION,
            apple_document,
            APPLE,
        )
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_ASSETLINKS,
            android_document,
            ANDROID,
        )
        .build()
}

async fn jwks(State(state): State<WellKnownState>) -> impl IntoResponse {
    Json(state.keys.jwks())
}

async fn apple_document(
    State(state): State<WellKnownState>,
) -> Result<impl IntoResponse, ApiHttpError> {
    let document = apple_app_site_association(&state.services.config()).ok_or_else(|| {
        ApiError::not_found("this instance vouches for no iOS app")
            .with_error_key("apple_app_site_association_not_configured")
    })?;
    Ok((
        [(header::CACHE_CONTROL, ASSOCIATION_CACHE_CONTROL)],
        Json(document),
    ))
}

async fn android_document(
    State(state): State<WellKnownState>,
) -> Result<impl IntoResponse, ApiHttpError> {
    let document = asset_links(&state.services.config()).ok_or_else(|| {
        ApiError::not_found("this instance vouches for no Android app")
            .with_error_key("asset_links_not_configured")
    })?;
    Ok((
        [(header::CACHE_CONTROL, ASSOCIATION_CACHE_CONTROL)],
        Json(document),
    ))
}

#[must_use]
pub fn apple_app_site_association(services: &ServicesConfig) -> Option<AppleAppSiteAssociation> {
    services
        .gateway_config()?
        .vouched_apps()?
        .apple_app_site_association()
}

#[must_use]
pub fn asset_links(services: &ServicesConfig) -> Option<AssetLinks> {
    services.gateway_config()?.vouched_apps()?.asset_links()
}
