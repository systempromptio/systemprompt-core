//! Agent-card listing endpoints with default-first ordering.
//!
//! The listing is public. Only an administrator gets every configured agent
//! as its full card; every other caller, signed in or not, gets the enabled
//! agents only, each as [`AgentCard::public_view`]: the system instructions,
//! the runtime status (process id and port) and the MCP server list are kept
//! for an administrator. The body depends on the caller, so it is marked
//! private and uncacheable.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, VARY};
use axum::response::IntoResponse;
use axum::{Extension, Json};
use systemprompt_database::{ServiceModule, ServiceRepository};
use systemprompt_identifiers::ServiceName;
use systemprompt_models::auth::UserType;
use systemprompt_models::{CollectionResponse, RequestContext};

use systemprompt_agent::models::a2a::{AgentCard, AgentExtension, McpServerMetadata};
use systemprompt_agent::services::registry::{AgentRegistry, CardSite};
use systemprompt_manifest::AgentConfig;

use super::AgentRegistryState;

pub async fn handle_agent_registry(
    Extension(req_ctx): Extension<RequestContext>,
    State(state): State<AgentRegistryState>,
) -> impl IntoResponse {
    let registry = AgentRegistry::new(&state.services);
    let site = state.site.card_site();

    let administrator = req_ctx.user_type() == UserType::Admin;
    let agents = if administrator {
        registry.list_agents()
    } else {
        registry.list_enabled_agents(state.site.cloud)
    };
    let mut agent_cards = build_agent_cards(&registry, &state.service_table, site, agents).await;
    sort_default_first(&mut agent_cards);
    if !administrator {
        agent_cards.iter_mut().for_each(AgentCard::public_view);
    }
    (
        [
            (CACHE_CONTROL, "private, no-store"),
            (VARY, "Authorization, Cookie"),
        ],
        Json(CollectionResponse::new(agent_cards)),
    )
        .into_response()
}

async fn build_agent_cards(
    registry: &AgentRegistry,
    service_repo: &ServiceRepository,
    site: CardSite<'_>,
    agents: Vec<AgentConfig>,
) -> Vec<AgentCard> {
    let mut agent_cards = Vec::new();

    for agent_config in agents {
        let service_name = ServiceName::new(agent_config.name.as_str());
        let runtime_status = match service_repo
            .find_service_by_name(ServiceModule::Agent, &service_name)
            .await
        {
            Ok(Some(service)) => (
                service.status.to_string(),
                Some(agent_config.port),
                service.pid.map(|p| p as u32),
            ),
            Ok(None) => ("NotStarted".to_owned(), Some(agent_config.port), None),
            Err(_) => ("Unknown".to_owned(), Some(agent_config.port), None),
        };

        let mcp_extensions = create_mcp_extensions_from_config(
            &agent_config.metadata.mcp_servers.include,
            site.api_external_url,
        );

        match registry.to_agent_card(
            &agent_config.name,
            site,
            mcp_extensions,
            Some(&runtime_status),
        ) {
            Ok(card) => {
                agent_cards.push(card);
            },
            Err(e) => {
                tracing::error!(error = %e, "Failed to convert agent to card");
            },
        }
    }

    agent_cards
}

fn is_default_card(card: &AgentCard) -> bool {
    card.capabilities
        .extensions
        .as_ref()
        .and_then(|exts| exts.iter().find(|e| e.uri == "systemprompt:service-status"))
        .and_then(|ext| ext.params.as_ref())
        .and_then(|p| p.get("default"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

fn sort_default_first(agent_cards: &mut [AgentCard]) {
    agent_cards.sort_by_key(|card| std::cmp::Reverse(is_default_card(card)));
}

pub fn create_mcp_extensions_from_config(
    server_names: &[String],
    base_url: &str,
) -> Vec<AgentExtension> {
    if server_names.is_empty() {
        return vec![];
    }

    let servers_info: Vec<McpServerMetadata> = server_names
        .iter()
        .map(|name| McpServerMetadata {
            name: name.clone(),
            endpoint: format!("{}/api/v1/mcp/{}/mcp", base_url, name),
            auth: "unknown".to_owned(),
            status: "unknown".to_owned(),
            version: None,
            tools: None,
        })
        .collect();

    let mcp_protocol_version = systemprompt_models::mcp::MCP_PROTOCOL_VERSION;

    vec![AgentExtension {
        uri: "systemprompt:mcp-tools".to_owned(),
        description: Some("MCP tool execution capabilities with server endpoints".to_owned()),
        required: Some(true),
        params: Some(serde_json::json!({
            "supported_protocols": [mcp_protocol_version],
            "servers": servers_info
        })),
    }]
}
