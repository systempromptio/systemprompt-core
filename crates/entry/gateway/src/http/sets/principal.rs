//! The principal-bound routes: `/me/provider-credentials` and
//! `/bridge/profile`, behind the kernel's gateway verifier, which attaches
//! the caller's [`GatewayPrincipal`] before the handler runs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Extension;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Method};
use axum::response::IntoResponse;
use systemprompt_ai::PersonalProviderCredentials;
use systemprompt_extension::router::{GatewayPath, GatewayPrincipal, RouteCondition, RouteSet};
use systemprompt_extension::{FromState, MissingDependency, Resolved, RouteGroup};
use systemprompt_gateway::GatewayHostHandles;
use systemprompt_models::ApiPaths;

use super::{TRAFFIC, absent, at, resolved_bridge};
use crate::http::bridge::{BridgeRouteState, profile};
use crate::http::provider_credentials::{self, ProviderCredentialsState};

/// The principal-bound routes' state: the personal credential view while
/// the `ai` member confers it, and the bridge state.
#[derive(Clone)]
pub struct PrincipalBoundState {
    pub credentials: Option<ProviderCredentialsState>,
    pub bridge: Option<BridgeRouteState>,
}

impl std::fmt::Debug for PrincipalBoundState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PrincipalBoundState")
            .field("credentials", &self.credentials.is_some())
            .field("bridge", &self.bridge.is_some())
            .finish()
    }
}

impl FromState for PrincipalBoundState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let host = r.get::<Arc<GatewayHostHandles>>()?;
        Ok(Self {
            credentials: r
                .optional::<Arc<PersonalProviderCredentials>>()
                .map(|credentials| ProviderCredentialsState {
                    host: GatewayHostHandles::clone(&host),
                    credentials,
                }),
            bridge: resolved_bridge(r)?,
        })
    }
}

#[must_use]
pub fn principal_bound_routes() -> RouteSet {
    RouteSet::gateway::<PrincipalBoundState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .when(RouteCondition::GatewayOperations)
        .route(
            Method::GET,
            "/me/provider-credentials",
            |State(state): State<PrincipalBoundState>,
             caller: Extension<GatewayPrincipal>| async move {
                match state.credentials {
                    Some(credentials) => provider_credentials::list(credentials, caller)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
        .route(
            Method::PUT,
            "/me/provider-credentials/{credential}",
            |State(state): State<PrincipalBoundState>,
             caller: Extension<GatewayPrincipal>,
             path: Path<String>,
             body| async move {
                match state.credentials {
                    Some(credentials) => provider_credentials::set(credentials, caller, path, body)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
        .route(
            Method::DELETE,
            "/me/provider-credentials/{credential}",
            |State(state): State<PrincipalBoundState>,
             caller: Extension<GatewayPrincipal>,
             path: Path<String>| async move {
                match state.credentials {
                    Some(credentials) => provider_credentials::delete(credentials, caller, path)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
        .route(
            Method::GET,
            at(ApiPaths::BRIDGE_PROFILE),
            |State(state): State<PrincipalBoundState>,
             Extension(caller): Extension<GatewayPrincipal>,
             headers: HeaderMap| async move {
                match state.bridge {
                    Some(bridge) => profile::profile(bridge, caller, headers)
                        .await
                        .into_response(),
                    None => absent(),
                }
            },
            TRAFFIC,
        )
        .build()
}
