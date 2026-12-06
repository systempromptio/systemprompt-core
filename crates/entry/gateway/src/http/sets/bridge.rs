//! The bridge routes `gateway-http` serves at its own prefixes.
//!
//! They are the manifest signing key, the caller's identity, the manifest,
//! plugin files, device enrolment, host preferences, usage, heartbeat and the
//! event stream. Each handler verifies the bridge bearer itself.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method};
use axum::response::IntoResponse;
use systemprompt_extension::router::{GatewayPath, RouteCondition, RouteSet, RouteSetBuilder};
use systemprompt_extension::{FromState, MissingDependency, Resolved, RouteGroup};
use systemprompt_models::ApiPaths;

use super::{TRAFFIC, absent, at, resolved_bridge};
use crate::http::bridge::plugin_archive::ArchiveMemo;
use crate::http::bridge::{
    BridgeRouteState, device, heartbeat, manifest, plugin_file, profile, profile_usage, stream,
    whoami,
};

/// The bridge routes' state: the bridge state when this host seeds the
/// bridge views, and the plugin archive memo the plugin file route shares.
#[derive(Clone)]
pub struct BridgeHttpState {
    pub bridge: Option<BridgeRouteState>,
    memo: ArchiveMemo,
}

impl std::fmt::Debug for BridgeHttpState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeHttpState")
            .field("bridge", &self.bridge.is_some())
            .finish_non_exhaustive()
    }
}

impl FromState for BridgeHttpState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            bridge: resolved_bridge(r)?,
            memo: ArchiveMemo::default(),
        })
    }
}

#[must_use]
pub fn bridge_routes() -> RouteSet {
    let set = RouteSet::gateway::<BridgeHttpState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .when(RouteCondition::GatewayOperations);
    preference_and_event_routes(identity_and_file_routes(set)).build()
}

fn identity_and_file_routes(
    set: RouteSetBuilder<BridgeHttpState>,
) -> RouteSetBuilder<BridgeHttpState> {
    set
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_PUBKEY),
            |State(state): State<BridgeHttpState>| async move {
                state.bridge.map_or_else(absent, |bridge| {
                    profile::pubkey(&bridge.signer).into_response()
                })
            },
            TRAFFIC,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_WHOAMI),
            |State(state): State<BridgeHttpState>, headers: HeaderMap| async move {
                match state.bridge {
                    Some(bridge) => whoami::handle(bridge, headers).await.into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_MANIFEST),
            |State(state): State<BridgeHttpState>, headers: HeaderMap| async move {
                match state.bridge {
                    Some(bridge) => manifest::manifest(bridge, headers).await.into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_PLUGIN_FILE_ROUTE),
            |State(state): State<BridgeHttpState>,
             headers: HeaderMap,
             path: Path<(String, String)>| async move {
                match state.bridge {
                    Some(bridge) => plugin_file::handle(state.memo, bridge, headers, path)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
        .route(
            Method::POST,
            at(ApiPaths::BRIDGE_DEVICE),
            |State(state): State<BridgeHttpState>, headers: HeaderMap, body| async move {
                match state.bridge {
                    Some(bridge) => device::enroll_self(bridge, headers, body)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
}

fn preference_and_event_routes(
    set: RouteSetBuilder<BridgeHttpState>,
) -> RouteSetBuilder<BridgeHttpState> {
    set.route(
        Method::POST,
        at(ApiPaths::BRIDGE_PROFILE_ENABLED_HOSTS),
        |State(state): State<BridgeHttpState>, headers: HeaderMap, body| async move {
            match state.bridge {
                Some(bridge) => profile::set_enabled_host(bridge, headers, body)
                    .await
                    .into_response(),
                None => absent(),
            }
        },
        TRAFFIC,
    )
    .route(
        Method::POST,
        at(ApiPaths::BRIDGE_PROFILE_HOST_MODEL_FILTER),
        |State(state): State<BridgeHttpState>, headers: HeaderMap, body| async move {
            match state.bridge {
                Some(bridge) => profile::set_host_model_filter(bridge, headers, body)
                    .await
                    .into_response(),
                None => absent(),
            }
        },
        TRAFFIC,
    )
    .route(
        Method::GET,
        at(ApiPaths::BRIDGE_PROFILE_USAGE),
        |State(state): State<BridgeHttpState>, headers: HeaderMap| async move {
            match state.bridge {
                Some(bridge) => profile_usage::handle(bridge, headers).await.into_response(),
                None => absent(),
            }
        },
        TRAFFIC,
    )
    .route(
        Method::POST,
        at(ApiPaths::BRIDGE_HEARTBEAT),
        |State(state): State<BridgeHttpState>, headers: HeaderMap, body| async move {
            match state.bridge {
                Some(bridge) => heartbeat::handle(bridge, headers, body)
                    .await
                    .into_response(),
                None => absent(),
            }
        },
        TRAFFIC,
    )
    .route(
        Method::GET,
        at(ApiPaths::BRIDGE_STREAM),
        |State(state): State<BridgeHttpState>, headers: HeaderMap| async move {
            match state.bridge {
                Some(bridge) => stream::handle(bridge, headers).await,
                None => absent(),
            }
        },
        TRAFFIC,
    )
}
