//! The MCP server registry listing.
//!
//! Each enabled server is projected with the endpoint synthesised from its
//! name; the configured remote endpoint of an external server is never
//! listed. An anonymous caller (anonymous or unknown user type) gets each
//! enabled server's name, description and endpoint only
//! ([`McpPublicServer`]); a caller who presented a credential gets the full
//! entry. The body depends on the caller, so it is marked private and
//! uncacheable. A registry that cannot be read answers
//! the fixed 5xx body with its cause logged, never an empty list.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, VARY};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::{Deserialize, Serialize};
use systemprompt_extension::router::ApiHttpError;
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::{CollectionResponse, RequestContext};
use systemprompt_traits::McpServerInfo;

use super::McpRegistryState;

#[derive(Debug, Serialize, Deserialize)]
pub struct McpRegistryServer {
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    pub enabled: bool,
    pub display_in_web: bool,
    pub oauth_required: bool,
    pub oauth_scopes: Vec<String>,
    pub endpoint: String,
    pub status: String,
}

impl From<McpServerInfo> for McpRegistryServer {
    fn from(server: McpServerInfo) -> Self {
        Self {
            endpoint: ApiPaths::mcp_server_endpoint(&server.name),
            status: if server.enabled {
                "enabled"
            } else {
                "disabled"
            }
            .to_owned(),
            name: server.name,
            version: server.version,
            description: server.description,
            port: server.port,
            enabled: server.enabled,
            display_in_web: server.display_in_web,
            oauth_required: server.oauth.required,
            oauth_scopes: server.oauth.scopes,
        }
    }
}

/// The registry entry an anonymous caller sees: identity and endpoint only.
#[derive(Debug, Serialize, Deserialize)]
pub struct McpPublicServer {
    pub name: String,
    pub description: String,
    pub endpoint: String,
}

impl From<McpServerInfo> for McpPublicServer {
    fn from(server: McpServerInfo) -> Self {
        Self {
            endpoint: ApiPaths::mcp_server_endpoint(&server.name),
            name: server.name,
            description: server.description,
        }
    }
}

pub async fn handle_mcp_registry(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<McpRegistryState>,
) -> Response {
    let servers = match state.registry.list_enabled_servers().await {
        Ok(servers) => servers,
        Err(e) => {
            return ApiHttpError::internal("Failed to retrieve MCP registry", e).into_response();
        },
    };
    if req_ctx.is_anonymous() {
        let public: Vec<McpPublicServer> = servers
            .into_iter()
            .filter(|server| server.enabled)
            .map(McpPublicServer::from)
            .collect();
        return private(Json(CollectionResponse::new(public)));
    }
    let listed: Vec<McpRegistryServer> = servers.into_iter().map(McpRegistryServer::from).collect();
    private(Json(CollectionResponse::new(listed)))
}

fn private(body: impl IntoResponse) -> Response {
    (
        [
            (CACHE_CONTROL, "private, no-store"),
            (VARY, "Authorization, Cookie"),
        ],
        body,
    )
        .into_response()
}
