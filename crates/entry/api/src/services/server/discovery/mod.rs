//! Hypermedia discovery and health-routing endpoints.
//!
//! Serves the root, core, agents, and MCP discovery documents that advertise
//! the gateway's endpoint topology (URLs derived from the configured external
//! base). Each document advertises a member's surface only while that member
//! is admitted (`identity-http` for OAuth, `agent-http` for the core
//! conversation routes, the agent registry, the event streams and the agent
//! card, `mcp-http` for the MCP registry), and the MCP proxy only while its
//! backends are provided; the kernel's agent proxy is always listed. It
//! assembles the public [`discovery_router`] and the
//! [`authenticated_discovery_router`] for the detailed health surface.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;
use std::sync::Arc;
use systemprompt_extension::SlotError;

use crate::error::ApiHttpError;
use systemprompt_database::DbPool;
use systemprompt_models::BuildIdentity;
use systemprompt_models::api::SingleResponse;
use systemprompt_models::modules::ApiPaths;
use systemprompt_runtime::AppContext;

use super::extension_readiness::readiness_layer;
use super::health::handle_health;
use super::health_detail::{diagnostics_layer, handle_health_detail};
use super::probes::{handle_livez, handle_readyz, seed_error};

mod blocks;

use blocks::{AGENT_HTTP, IDENTITY_HTTP, MCP_HTTP, admits, config_of, proxies_mcp, root_endpoints};

// JSON: an outgoing probe/discovery body is an open JSON document.
pub async fn handle_root_discovery(
    axum::extract::State(ctx): axum::extract::State<AppContext>,
) -> Result<Json<SingleResponse<serde_json::Value>>, ApiHttpError> {
    let config = config_of(&ctx)?;
    let base = &config.api_external_url;
    let mut wellknown = serde_json::Map::new();
    if admits(&ctx, IDENTITY_HTTP) {
        wellknown.insert(
            "oauth".to_owned(),
            json!(format!("{}{}", base, ApiPaths::WELLKNOWN_OAUTH_SERVER)),
        );
    }
    if admits(&ctx, AGENT_HTTP) {
        wellknown.insert(
            "agent".to_owned(),
            json!(format!("{}{}", base, ApiPaths::WELLKNOWN_AGENT_CARD)),
        );
    }
    let data = json!({
        "name": format!("{} API", config.sitename),
        "version": env!("CARGO_PKG_VERSION"),
        "build": ctx.kernel().state().get::<BuildIdentity>().map_err(seed_error)?,
        "description": "systemprompt.io OS API Gateway",
        "endpoints": root_endpoints(&ctx, &config, base)?,
        "wellknown": wellknown
    });

    Ok(Json(SingleResponse::new(data)))
}

// JSON: an outgoing probe/discovery body is an open JSON document.
pub async fn handle_core_discovery(
    axum::extract::State(ctx): axum::extract::State<AppContext>,
) -> Result<Json<SingleResponse<serde_json::Value>>, ApiHttpError> {
    let config = config_of(&ctx)?;
    let base = &config.api_external_url;
    let mut endpoints = serde_json::Map::new();
    if admits(&ctx, AGENT_HTTP) {
        endpoints.insert(
            "contexts".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::CORE_CONTEXTS),
                "description": "Conversation context management",
                "methods": ["GET", "POST", "DELETE"]
            }),
        );
        endpoints.insert(
            "tasks".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::CORE_TASKS),
                "description": "Task management for agent operations",
                "methods": ["GET", "POST", "PUT", "DELETE"]
            }),
        );
        endpoints.insert(
            "artifacts".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::CORE_ARTIFACTS),
                "description": "Artifact storage and retrieval",
                "methods": ["GET", "POST", "DELETE"]
            }),
        );
    }
    if admits(&ctx, IDENTITY_HTTP) {
        endpoints.insert(
            "oauth".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::OAUTH_BASE),
                "description": "OAuth2/OIDC authentication endpoints"
            }),
        );
    }
    let data = json!({
        "name": "Core Services",
        "description": "Core conversation, task, and artifact management APIs",
        "endpoints": endpoints
    });
    Ok(Json(SingleResponse::new(data)))
}

// JSON: an outgoing probe/discovery body is an open JSON document.
pub async fn handle_agents_discovery(
    axum::extract::State(ctx): axum::extract::State<AppContext>,
) -> Result<Json<SingleResponse<serde_json::Value>>, ApiHttpError> {
    let config = config_of(&ctx)?;
    let base = &config.api_external_url;
    let mut endpoints = serde_json::Map::new();
    if admits(&ctx, AGENT_HTTP) {
        endpoints.insert(
            "registry".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::AGENTS_REGISTRY),
                "description": "List and discover available agents",
                "methods": ["GET"]
            }),
        );
    }
    endpoints.insert(
        "proxy".to_owned(),
        json!({
            "href": format!("{}{}/<agent_id>/", base, ApiPaths::AGENTS_BASE),
            "description": "Proxy requests to specific agents",
            "methods": ["GET", "POST"]
        }),
    );
    let data = json!({
        "name": "Agent Services",
        "description": "A2A protocol agent registry and proxy",
        "endpoints": endpoints
    });
    Ok(Json(SingleResponse::new(data)))
}

// JSON: an outgoing probe/discovery body is an open JSON document.
pub async fn handle_mcp_discovery(
    axum::extract::State(ctx): axum::extract::State<AppContext>,
) -> Result<Json<SingleResponse<serde_json::Value>>, ApiHttpError> {
    let config = config_of(&ctx)?;
    let base = &config.api_external_url;
    let mut endpoints = serde_json::Map::new();
    if admits(&ctx, MCP_HTTP) {
        endpoints.insert(
            "registry".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::MCP_REGISTRY),
                "description": "List and discover available MCP servers",
                "methods": ["GET"]
            }),
        );
    }
    if proxies_mcp(&ctx) {
        endpoints.insert(
            "proxy".to_owned(),
            json!({
                "href": format!("{}{}/<server_name>/mcp", base, ApiPaths::MCP_BASE),
                "description": "Proxy requests to specific MCP servers",
                "methods": ["GET", "POST"]
            }),
        );
    }
    let data = json!({
        "name": "MCP Services",
        "description": "Model Context Protocol server registry and proxy",
        "endpoints": endpoints
    });
    Ok(Json(SingleResponse::new(data)))
}

pub fn discovery_router(ctx: &AppContext) -> Result<Router, SlotError> {
    Ok(Router::new()
        .route(ApiPaths::DISCOVERY, get(handle_root_discovery))
        .route(ApiPaths::HEALTH, get(handle_health))
        .route(ApiPaths::HEALTH_ROOT, get(handle_health))
        .route(ApiPaths::LIVEZ, get(handle_livez))
        .route(ApiPaths::READYZ, get(handle_readyz))
        .route(ApiPaths::CORE_BASE, get(handle_core_discovery))
        .route(ApiPaths::AGENTS_BASE, get(handle_agents_discovery))
        .route(ApiPaths::MCP_BASE, get(handle_mcp_discovery))
        .layer(config_state_layer(ctx)?)
        .layer(readiness_layer(ctx)?)
        .with_state(ctx.clone()))
}

pub fn probes_router(ctx: &AppContext) -> Result<Router, SlotError> {
    Ok(Router::new()
        .route(ApiPaths::HEALTH, get(handle_health))
        .route(ApiPaths::HEALTH_ROOT, get(handle_health))
        .route(ApiPaths::LIVEZ, get(handle_livez))
        .route(ApiPaths::READYZ, get(handle_readyz))
        .layer(config_state_layer(ctx)?)
        .layer(readiness_layer(ctx)?)
        .with_state(ctx.clone()))
}

fn config_state_layer(
    ctx: &AppContext,
) -> Result<
    axum::Extension<Arc<systemprompt_scheduler::repository::ConfigReconcileRepository>>,
    systemprompt_provider_contracts::MissingDependency,
> {
    Ok(axum::Extension(crate::repository::config_plane_state(
        ctx.kernel().state().get::<DbPool>()?,
    )))
}

pub fn authenticated_discovery_router(ctx: &AppContext) -> Result<Router, SlotError> {
    Ok(Router::new()
        .route(ApiPaths::HEALTH_DETAIL, get(handle_health_detail))
        .layer(readiness_layer(ctx)?)
        .layer(diagnostics_layer(ctx)?)
        .with_state(ctx.clone()))
}
