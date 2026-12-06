//! The bridge and harness release feeds and downloads, under their own
//! shared rate scope so an anonymous download never draws on inference
//! traffic's budget.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method};
use axum::response::IntoResponse;
use systemprompt_extension::router::{GatewayPath, RouteCondition, RouteSet, RouteSetBuilder};
use systemprompt_extension::{FromState, MissingDependency, Resolved, RouteGroup};
use systemprompt_models::ApiPaths;

use super::{RELEASE, absent, at, resolved_bridge};
use crate::http::bridge::BridgeRouteState;
use crate::http::bridge::release::{
    DownloadQuery, LatestQuery, ReleaseFeed, ReleaseProduct, ReleaseRoute, download_release, latest,
};

/// The release routes' state: the bridge state and one release feed per
/// product, each with its own cache.
#[derive(Clone)]
pub struct ReleaseState {
    pub bridge: Option<BridgeRouteState>,
    bridge_feed: Arc<ReleaseFeed>,
    harness_feed: Arc<ReleaseFeed>,
}

impl std::fmt::Debug for ReleaseState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReleaseState")
            .field("bridge", &self.bridge.is_some())
            .finish_non_exhaustive()
    }
}

fn release_feed() -> Result<Arc<ReleaseFeed>, MissingDependency> {
    ReleaseFeed::new().map(Arc::new).map_err(|error| {
        tracing::error!(error = %error, "the bridge release feed does not build");
        MissingDependency::of::<ReleaseFeed>()
    })
}

impl FromState for ReleaseState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            bridge: resolved_bridge(r)?,
            bridge_feed: release_feed()?,
            harness_feed: release_feed()?,
        })
    }
}

#[must_use]
pub fn release_routes() -> RouteSet {
    let set = RouteSet::gateway::<ReleaseState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .when(RouteCondition::GatewayOperations);
    harness_feed_routes(bridge_feed_routes(set)).build()
}

fn bridge_feed_routes(set: RouteSetBuilder<ReleaseState>) -> RouteSetBuilder<ReleaseState> {
    set
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_LATEST),
            |State(state): State<ReleaseState>, headers: HeaderMap, query: Query<LatestQuery>| async move {
                match state.bridge {
                    Some(bridge) => latest(ReleaseProduct::Bridge, bridge, state.bridge_feed, headers, query)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            RELEASE,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_DOWNLOAD_ROUTE),
            |State(state): State<ReleaseState>,
             headers: HeaderMap,
             path: Path<String>,
             query: Query<DownloadQuery>| async move {
                match state.bridge {
                    Some(bridge) => download_release(
                        ReleaseRoute {
                            product: ReleaseProduct::Bridge,
                            state: bridge,
                            feed: state.bridge_feed,
                        },
                        headers,
                        path,
                        query,
                    )
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            RELEASE,
        )
}

fn harness_feed_routes(set: RouteSetBuilder<ReleaseState>) -> RouteSetBuilder<ReleaseState> {
    set
        .route(
            Method::GET,
            at(ApiPaths::HARNESS_LATEST),
            |State(state): State<ReleaseState>, headers: HeaderMap, query: Query<LatestQuery>| async move {
                match state.bridge {
                    Some(bridge) => latest(ReleaseProduct::Harness, bridge, state.harness_feed, headers, query)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            RELEASE,
        )
        .route(
            Method::GET,
            at(ApiPaths::HARNESS_DOWNLOAD_ROUTE),
            |State(state): State<ReleaseState>,
             headers: HeaderMap,
             path: Path<String>,
             query: Query<DownloadQuery>| async move {
                match state.bridge {
                    Some(bridge) => download_release(
                        ReleaseRoute {
                            product: ReleaseProduct::Harness,
                            state: bridge,
                            feed: state.harness_feed,
                        },
                        headers,
                        path,
                        query,
                    )
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            RELEASE,
        )
}
