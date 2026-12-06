//! The A2A proxy and the agents discovery document at `/api/v1/agents`.
//!
//! [`proxy_routes`] answers every method at `/{service_name}` and
//! `/{service_name}/{*path}`, authenticated with the A2A context, the agent
//! body limit and the shared `agents` proxy scope, so a caller has one proxy
//! budget across both routes. Each request is handed to the kernel's engine
//! through the conferred [`AgentProxyEngine`]; the member reads none of the
//! credentials, keys or services state the forwarding uses.
//!
//! [`discovery_routes`] serves `GET /api/v1/agents`, public and unthrottled:
//! the registry and proxy links under the configured external URL. The
//! registry set at `/api/v1/agents/registry` is this member's too and
//! unconditional, so the discovery document, the registry and the proxy are
//! served together or not at all; within the one router the literal
//! `/registry` route wins over `/{service_name}`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Request, State};
use axum::http::Method;
use axum::response::Response;
use serde_json::json;
use systemprompt_agent::services::registry::AgentCardSite;
use systemprompt_extension::router::{
    AgentProxyEngine, ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateLimit, Resolved, RouteGroup,
    SharedRateScope,
};
use systemprompt_models::api::SingleResponse;
use systemprompt_models::modules::ApiPaths;

const PROXY: RouteSpec = RouteSpec::new(
    AuthzPolicy::authenticated(),
    ContextKind::A2a,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::AgentProxy),
        body: BodyLimit::Agent,
    },
);

const DISCOVERY: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::unthrottled(),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the A2A proxy routes: the conferred engine handle.
#[derive(Debug, Clone)]
pub struct AgentProxyState {
    engine: AgentProxyEngine,
}

impl FromState for AgentProxyState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            engine: r.get::<AgentProxyEngine>()?,
        })
    }
}

#[must_use]
pub fn proxy_routes() -> RouteSet {
    RouteSet::at::<AgentProxyState>(BasePath::Api(ApiBase::Agents), RouteGroup::Agent)
        .route_any("/{service_name}", forward_root, PROXY)
        .route_any("/{service_name}/{*path}", forward_path, PROXY)
        .build()
}

async fn forward_root(
    State(state): State<AgentProxyState>,
    Path(service_name): Path<String>,
    request: Request,
) -> Response {
    state
        .engine
        .forward(service_name, String::new(), request)
        .await
}

async fn forward_path(
    State(state): State<AgentProxyState>,
    Path((service_name, path)): Path<(String, String)>,
    request: Request,
) -> Response {
    state.engine.forward(service_name, path, request).await
}

/// Router-scoped state of the agents discovery document: the open agent-card
/// site the `agent` member provides, for its external URL.
#[derive(Debug, Clone)]
pub struct AgentDiscoveryState {
    site: Arc<AgentCardSite>,
}

impl FromState for AgentDiscoveryState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            site: r.get::<Arc<AgentCardSite>>()?,
        })
    }
}

#[must_use]
pub fn discovery_routes() -> RouteSet {
    RouteSet::at::<AgentDiscoveryState>(BasePath::Api(ApiBase::Agents), RouteGroup::Discovery)
        .route(Method::GET, "/", discovery, DISCOVERY)
        .build()
}

// JSON: an outgoing discovery body is an open JSON document.
async fn discovery(
    State(state): State<AgentDiscoveryState>,
) -> Json<SingleResponse<serde_json::Value>> {
    let base = &state.site.api_external_url;
    Json(SingleResponse::new(json!({
        "name": "Agent Services",
        "description": "A2A protocol agent registry and proxy",
        "endpoints": {
            "registry": {
                "href": format!("{}{}", base, ApiPaths::AGENTS_REGISTRY),
                "description": "List and discover available agents",
                "methods": ["GET"]
            },
            "proxy": {
                "href": format!("{}{}/<agent_id>/", base, ApiPaths::AGENTS_BASE),
                "description": "Proxy requests to specific agents",
                "methods": ["GET", "POST"]
            }
        }
    })))
}
