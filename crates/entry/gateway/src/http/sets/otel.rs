//! The credential-gated `/otel` ingest as a `gateway-http` gateway
//! declaration, linked only in a server built with the `otel` feature.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Request, State};
use axum::http::Method;
use systemprompt_extension::router::{
    BuildFeature, GatewayPath, GatewayRouteDecl, RouteCondition, RouteSet,
};
use systemprompt_extension::{Contributions, RouteGroup};
use systemprompt_models::ApiPaths;

use super::TRAFFIC;
use crate::http::state::GatewayHttpState;

#[must_use]
pub fn otel_routes() -> RouteSet {
    RouteSet::gateway::<GatewayHttpState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .when(RouteCondition::GatewayOperations)
        .when(RouteCondition::Feature(BuildFeature::Otel))
        .route(
            Method::POST,
            ApiPaths::OTEL,
            |State(state): State<GatewayHttpState>, request: Request| async move {
                crate::http::otel::handle(state, request).await
            },
            TRAFFIC,
        )
        .route(
            Method::POST,
            ApiPaths::OTEL_REST_ROUTE,
            |State(state): State<GatewayHttpState>, request: Request| async move {
                crate::http::otel::handle(state, request).await
            },
            TRAFFIC,
        )
        .build()
}

pub(crate) fn contribute(c: &mut Contributions<'_>) {
    c.gateway_route(GatewayRouteDecl::new(otel_routes()).verified_by_handler());
}
