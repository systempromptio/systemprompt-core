//! The blocks the discovery documents are assembled from, and the admission
//! and provision reads that decide which of them a document carries.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use serde_json::json;
use systemprompt_extension::router::DynProxyBackendResolver;
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::UiSessionDiscovery;
use systemprompt_models::api::ApiError;
use systemprompt_models::modules::ApiPaths;
use systemprompt_runtime::AppContext;

use super::super::probes::seed_error;
use crate::error::ApiHttpError;

// JSON: the documents member's discovery block, merged verbatim.
fn documents_block(ctx: &AppContext, base: &str) -> Result<serde_json::Value, ApiHttpError> {
    super::super::boot_steps::documents_kernel(ctx).map_or_else(
        || Ok(json!({ "enabled": false })),
        |documents| {
            documents
                .discovery(&ctx.kernel().resolved(), base)
                .map_err(|source| {
                    ApiHttpError::from(ApiError::internal("documents discovery", source))
                })
        },
    )
}

pub(super) const AGENT_HTTP: &str = "agent-http";
pub(super) const MCP_HTTP: &str = "mcp-http";
pub(super) const IDENTITY_HTTP: &str = "identity-http";

pub(super) fn admits(ctx: &AppContext, member: &str) -> bool {
    ctx.admitted()
        .built()
        .standing_of(&ExtensionId::new(member))
        .is_some()
}

pub(super) fn proxies_mcp(ctx: &AppContext) -> bool {
    ctx.kernel()
        .state()
        .find::<DynProxyBackendResolver>()
        .is_some()
}

pub(super) fn config_of(ctx: &AppContext) -> Result<Arc<Config>, ApiHttpError> {
    let config = ctx
        .kernel()
        .state()
        .get::<Arc<Config>>()
        .map_err(seed_error)?;
    Ok(Arc::clone(config))
}

// JSON: one block of the open root discovery document.
fn oauth_block(config: &Config, base: &str) -> serde_json::Value {
    json!({
        "href": format!("{}{}", base, ApiPaths::OAUTH_BASE),
        "description": "OAuth2/OIDC authentication and WebAuthn",
        "endpoints": {
            "authorize": format!("{}{}", base, ApiPaths::OAUTH_AUTHORIZE),
            "token": format!("{}{}", base, ApiPaths::OAUTH_TOKEN),
            "userinfo": format!("{}{}/userinfo", base, ApiPaths::OAUTH_BASE),
            "introspect": format!("{}{}/introspect", base, ApiPaths::OAUTH_BASE),
            "revoke": format!("{}{}/revoke", base, ApiPaths::OAUTH_BASE),
            "webauthn": format!("{}{}/webauthn", base, ApiPaths::OAUTH_BASE)
        },
        "ui_session_supported": true,
        "ui_session": UiSessionDiscovery::from_config(&config.ui_session),
        "device_link_ui_session_supported": true
    })
}

// JSON: one block of the open root discovery document.
fn agents_block(ctx: &AppContext, base: &str) -> serde_json::Value {
    let mut endpoints = serde_json::Map::new();
    let registry =
        admits(ctx, AGENT_HTTP).then(|| format!("{}{}", base, ApiPaths::AGENTS_REGISTRY));
    let href = registry
        .clone()
        .unwrap_or_else(|| format!("{}{}", base, ApiPaths::AGENTS_BASE));
    if let Some(registry) = registry {
        endpoints.insert("registry".to_owned(), json!(registry));
    }
    endpoints.insert(
        "proxy".to_owned(),
        json!(format!("{}{}{{agent_id}}", base, ApiPaths::AGENTS_BASE)),
    );
    json!({
        "href": href,
        "description": "A2A protocol agent registry and proxy",
        "endpoints": endpoints
    })
}

// JSON: one block of the open root discovery document.
fn mcp_block(ctx: &AppContext, base: &str) -> Option<serde_json::Value> {
    let mut endpoints = serde_json::Map::new();
    if admits(ctx, MCP_HTTP) {
        endpoints.insert(
            "registry".to_owned(),
            json!(format!("{}{}", base, ApiPaths::MCP_REGISTRY)),
        );
    }
    if proxies_mcp(ctx) {
        endpoints.insert(
            "proxy".to_owned(),
            json!(format!("{}{}{{server_name}}", base, ApiPaths::MCP_BASE)),
        );
    }
    let href = endpoints
        .get("registry")
        .or_else(|| endpoints.get("proxy"))?
        .clone();
    Some(json!({
        "href": href,
        "description": "MCP server registry and lifecycle management",
        "endpoints": endpoints
    }))
}

// JSON: the endpoint blocks of the open root discovery document, one per
// surface whose owner is admitted.
pub(super) fn root_endpoints(
    ctx: &AppContext,
    config: &Config,
    base: &str,
) -> Result<serde_json::Map<String, serde_json::Value>, ApiHttpError> {
    let agent = admits(ctx, AGENT_HTTP);
    let mut endpoints = serde_json::Map::new();
    endpoints.insert(
        "health".to_owned(),
        json!(format!("{}{}", base, ApiPaths::HEALTH)),
    );
    if admits(ctx, IDENTITY_HTTP) {
        endpoints.insert("oauth".to_owned(), oauth_block(config, base));
    }
    if agent {
        endpoints.insert(
            "core".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::CORE_BASE),
                "description": "Core conversation, task, and artifact management",
                "endpoints": {
                    "contexts": format!("{}{}", base, ApiPaths::CORE_CONTEXTS),
                    "tasks": format!("{}{}", base, ApiPaths::CORE_TASKS),
                    "artifacts": format!("{}{}", base, ApiPaths::CORE_ARTIFACTS)
                }
            }),
        );
    }
    endpoints.insert("agents".to_owned(), agents_block(ctx, base));
    if let Some(mcp) = mcp_block(ctx, base) {
        endpoints.insert("mcp".to_owned(), mcp);
    }
    if agent {
        endpoints.insert(
            "stream".to_owned(),
            json!({
                "href": format!("{}{}", base, ApiPaths::STREAM_BASE),
                "description": "Server-Sent Events (SSE) for real-time updates",
                "endpoints": {
                    "contexts": format!("{}{}", base, ApiPaths::STREAM_CONTEXTS)
                }
            }),
        );
    }
    endpoints.insert("documents".to_owned(), documents_block(ctx, base)?);
    Ok(endpoints)
}
