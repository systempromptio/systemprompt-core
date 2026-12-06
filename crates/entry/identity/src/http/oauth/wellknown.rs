//! The OAuth and OIDC metadata documents `identity-http` serves at the web
//! root, as one route set ([`oauth_metadata_routes`]).
//!
//! `/.well-known/oauth-authorization-server`,
//! `/.well-known/openid-configuration` and
//! `/.well-known/oauth-protected-resource` are each served at both slash
//! forms, and the protected-resource document also under any path below it
//! (`/.well-known/oauth-protected-resource/{*path}`, the per-MCP-server form).
//! Every route answers `GET` with its document and `OPTIONS` with `200`,
//! public with the public context and no rate limit, in the well-known role
//! group. The documents read [`DiscoveryState`]: the identity configuration
//! view and the signing keys conferred on `identity-http`, and the MCP
//! registry when one is provided.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use systemprompt_extension::router::{
    BasePath, BodyLimit, RouteLimits, RouteSet, RouteSetBuilder, RouteSpec, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateLimit, Resolved, RouteGroup,
};
use systemprompt_models::modules::ApiPaths;
use systemprompt_security::keys::SigningKeys;
use systemprompt_traits::McpRegistryProvider;

use super::discovery::{
    DiscoveryState, handle_oauth_protected_resource, handle_oauth_protected_resource_with_path,
    handle_well_known,
};
use crate::http::IdentityHttpHost;

const META: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::unthrottled(),
        body: BodyLimit::Default,
    },
);

impl FromState for DiscoveryState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let host = r.get::<Arc<IdentityHttpHost>>()?;
        Ok(Self::from_config(
            &host.config,
            &r.get::<SigningKeys>()?,
            r.optional::<Arc<dyn McpRegistryProvider>>(),
        ))
    }
}

async fn preflight() -> StatusCode {
    StatusCode::OK
}

#[must_use]
pub fn oauth_metadata_routes() -> RouteSet {
    let set = RouteSet::at::<DiscoveryState>(BasePath::Web(WebBase::Root), RouteGroup::WellKnown)
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_OAUTH_SERVER,
            handle_well_known,
            META,
        )
        .route(
            Method::OPTIONS,
            ApiPaths::WELLKNOWN_OAUTH_SERVER,
            preflight,
            META,
        )
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_OAUTH_SERVER_SLASHED,
            handle_well_known,
            META,
        )
        .route(
            Method::OPTIONS,
            ApiPaths::WELLKNOWN_OAUTH_SERVER_SLASHED,
            preflight,
            META,
        )
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_OPENID_CONFIG,
            handle_well_known,
            META,
        )
        .route(
            Method::OPTIONS,
            ApiPaths::WELLKNOWN_OPENID_CONFIG,
            preflight,
            META,
        )
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_OPENID_CONFIG_SLASHED,
            handle_well_known,
            META,
        )
        .route(
            Method::OPTIONS,
            ApiPaths::WELLKNOWN_OPENID_CONFIG_SLASHED,
            preflight,
            META,
        );
    protected_resource_routes(set).build()
}

fn protected_resource_routes(
    set: RouteSetBuilder<DiscoveryState>,
) -> RouteSetBuilder<DiscoveryState> {
    set.route(
        Method::GET,
        ApiPaths::WELLKNOWN_OAUTH_PROTECTED,
        handle_oauth_protected_resource,
        META,
    )
    .route(
        Method::OPTIONS,
        ApiPaths::WELLKNOWN_OAUTH_PROTECTED,
        preflight,
        META,
    )
    .route(
        Method::GET,
        ApiPaths::WELLKNOWN_OAUTH_PROTECTED_SLASHED,
        handle_oauth_protected_resource,
        META,
    )
    .route(
        Method::OPTIONS,
        ApiPaths::WELLKNOWN_OAUTH_PROTECTED_SLASHED,
        preflight,
        META,
    )
    .route(
        Method::GET,
        ApiPaths::WELLKNOWN_OAUTH_PROTECTED_ROUTE,
        handle_oauth_protected_resource_with_path,
        META,
    )
    .route(
        Method::OPTIONS,
        ApiPaths::WELLKNOWN_OAUTH_PROTECTED_ROUTE,
        preflight,
        META,
    )
}
