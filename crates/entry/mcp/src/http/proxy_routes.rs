//! The MCP proxy and the MCP discovery document at `/api/v1/mcp`.
//!
//! [`proxy_routes`] is mounted only while this member's MCP backends are
//! provided (`McpProxyBackends`; otherwise 404). It defers to its handler
//! (the OAuth challenge) with the MCP context, the default body limit and the
//! shared `mcp` proxy scope, so a caller has one proxy budget across its
//! three routes: a service's protected-resource and authorization-server
//! metadata and every method at `/{service_name}/{*path}`. Each request is
//! handed to the kernel's engine through the conferred [`McpProxyEngine`];
//! the two metadata documents are answered by that engine, which holds the
//! MCP registry and the configuration they read.
//!
//! [`discovery_routes`] serves `GET /api/v1/mcp`, public and unthrottled:
//! the registry link, and the proxy link while the backends are provided,
//! under the external URL of the [`McpHttpSettings`] this member provides.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Request, State};
use axum::http::Method;
use axum::response::Response;
use serde_json::json;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, DynProxyBackendResolver, MCP_AUTHORIZATION_SERVER,
    MCP_PROTECTED_RESOURCE, McpProxyEngine, RouteCondition, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateLimit, Resolved, RouteGroup,
    SharedRateScope,
};
use systemprompt_manifest::Config;
use systemprompt_models::api::SingleResponse;
use systemprompt_models::modules::ApiPaths;

const PROXY: RouteSpec = RouteSpec::new(
    AuthzPolicy::deferred_to_handler(),
    ContextKind::Mcp,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::McpProxy),
        body: BodyLimit::Default,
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

/// Router-scoped state of the MCP proxy routes: the conferred engine handle.
#[derive(Debug, Clone)]
pub struct McpProxyState {
    engine: McpProxyEngine,
}

impl FromState for McpProxyState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            engine: r.get::<McpProxyEngine>()?,
        })
    }
}

#[must_use]
pub fn proxy_routes() -> RouteSet {
    RouteSet::at::<McpProxyState>(BasePath::Api(ApiBase::Mcp), RouteGroup::McpAndStream)
        .when(RouteCondition::McpProxyBackends)
        .route(
            Method::GET,
            "/{service_name}/mcp/.well-known/oauth-protected-resource",
            protected_resource,
            PROXY,
        )
        .route(
            Method::GET,
            "/{service_name}/mcp/.well-known/oauth-authorization-server",
            authorization_server,
            PROXY,
        )
        .route_any("/{service_name}/{*path}", forward_path, PROXY)
        .build()
}

async fn protected_resource(
    State(state): State<McpProxyState>,
    Path(service_name): Path<String>,
    request: Request,
) -> Response {
    state
        .engine
        .forward(service_name, MCP_PROTECTED_RESOURCE.to_owned(), request)
        .await
}

async fn authorization_server(
    State(state): State<McpProxyState>,
    Path(service_name): Path<String>,
    request: Request,
) -> Response {
    state
        .engine
        .forward(service_name, MCP_AUTHORIZATION_SERVER.to_owned(), request)
        .await
}

async fn forward_path(
    State(state): State<McpProxyState>,
    Path((service_name, path)): Path<(String, String)>,
    request: Request,
) -> Response {
    state.engine.forward(service_name, path, request).await
}

/// The external URL the MCP discovery document links under, copied out of
/// the configuration by the member's provide fn.
#[derive(Debug, Clone)]
pub struct McpHttpSettings {
    api_external_url: Arc<str>,
}

impl McpHttpSettings {
    #[must_use]
    pub fn of(config: &Config) -> Self {
        Self {
            api_external_url: Arc::from(config.api_external_url.as_str()),
        }
    }
}

/// Router-scoped state of the MCP discovery document.
#[derive(Debug, Clone)]
pub struct McpDiscoveryState {
    settings: McpHttpSettings,
    proxies: bool,
}

impl FromState for McpDiscoveryState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            settings: r.get::<McpHttpSettings>()?,
            proxies: r.optional::<DynProxyBackendResolver>().is_some(),
        })
    }
}

#[must_use]
pub fn discovery_routes() -> RouteSet {
    RouteSet::at::<McpDiscoveryState>(BasePath::Api(ApiBase::Mcp), RouteGroup::Discovery)
        .route(Method::GET, "/", discovery, DISCOVERY)
        .build()
}

// JSON: an outgoing discovery body is an open JSON document.
async fn discovery(
    State(state): State<McpDiscoveryState>,
) -> Json<SingleResponse<serde_json::Value>> {
    let base = &state.settings.api_external_url;
    let mut endpoints = serde_json::Map::new();
    endpoints.insert(
        "registry".to_owned(),
        json!({
            "href": format!("{}{}", base, ApiPaths::MCP_REGISTRY),
            "description": "List and discover available MCP servers",
            "methods": ["GET"]
        }),
    );
    if state.proxies {
        endpoints.insert(
            "proxy".to_owned(),
            json!({
                "href": format!("{}{}/<server_name>/mcp", base, ApiPaths::MCP_BASE),
                "description": "Proxy requests to specific MCP servers",
                "methods": ["GET", "POST"]
            }),
        );
    }
    Json(SingleResponse::new(json!({
        "name": "MCP Services",
        "description": "Model Context Protocol server registry and proxy",
        "endpoints": endpoints
    })))
}
