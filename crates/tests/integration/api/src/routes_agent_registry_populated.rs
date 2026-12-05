//! Agent-card listing against a registry that actually has an agent in it.
//!
//! The default bootstrap writes an empty services `config.yaml`, so
//! `handle_agent_registry` never gets past `AgentRegistry::new()` and the card
//! builder is never exercised. Opting into the messaging bootstrap seeds one
//! enabled agent, which lets the card builder run for real: the runtime status
//! it attaches is read from the `services` table, so the same agent yields
//! `NotStarted` with no row and the row's own status once one exists. Only an
//! administrator is shown the full card; every other caller its identity.

use axum::Extension;
use systemprompt_agent_entry::http::registry::create_mcp_extensions_from_config;
use systemprompt_agent_entry::http::registry_routes;
use systemprompt_database::DbPool;
use systemprompt_models::auth::UserType;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, ensure_messaging_bootstrap, seed_running_service, test_app_context_on,
    test_db_pool, test_messaging_agent,
};
use tower::ServiceExt;

use super::common::{body_to_string, empty_get, request_context};

async fn setup() -> anyhow::Result<(DbPool, std::sync::Arc<systemprompt_runtime::AppContext>)> {
    let b = ensure_messaging_bootstrap();
    let pool = test_db_pool().await;
    let ctx = test_app_context_on(&b).await;
    Ok((pool, ctx))
}

async fn list_cards() -> anyhow::Result<serde_json::Value> {
    list_cards_as(UserType::Admin).await
}

async fn list_cards_as(user_type: UserType) -> anyhow::Result<serde_json::Value> {
    let (_pool, ctx) = setup().await?;
    let app = crate::common::mounted_set(&ctx, registry_routes()).layer(Extension(
        request_context("registry_reader").with_user_type(user_type),
    ));
    let resp = app.oneshot(empty_get("/")).await?;
    let (status, body) = body_to_string(resp).await?;
    assert_eq!(status.as_u16(), 200, "{body}");
    Ok(serde_json::from_str(&body)?)
}

fn card_for<'a>(listing: &'a serde_json::Value, name: &str) -> Option<&'a serde_json::Value> {
    listing["data"]
        .as_array()
        .or_else(|| listing.as_array())?
        .iter()
        .find(|c| c["name"].as_str() == Some(name) || c["displayName"].as_str() == Some(name))
}

#[tokio::test]
async fn the_registry_lists_a_card_for_the_configured_agent() -> anyhow::Result<()> {
    let listing = list_cards().await?;
    let items = listing["data"]
        .as_array()
        .or_else(|| listing.as_array())
        .cloned()
        .unwrap_or_default();

    assert!(
        !items.is_empty(),
        "a configured agent must produce a card: {listing}"
    );
    Ok(())
}

#[tokio::test]
async fn a_card_reports_the_status_of_the_agents_service_row() -> anyhow::Result<()> {
    let agent = test_messaging_agent();
    let (_pool, ctx) = setup().await?;
    seed_running_service(&ctx, agent, "agent", 9250).await?;

    let app = crate::common::mounted_set(&ctx, registry_routes()).layer(Extension(
        request_context("registry_reader").with_user_type(UserType::Admin),
    ));
    let resp = app.oneshot(empty_get("/")).await?;
    let (status, body) = body_to_string(resp).await?;
    assert_eq!(status.as_u16(), 200, "{body}");

    let listing: serde_json::Value = serde_json::from_str(&body)?;
    let card = card_for(&listing, agent)
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    assert!(
        body.contains("running"),
        "the card must carry the service row's status: {card}"
    );
    Ok(())
}

#[tokio::test]
async fn a_caller_other_than_an_administrator_gets_each_card_with_its_identity_only()
-> anyhow::Result<()> {
    for user_type in [UserType::Anon, UserType::User] {
        identity_only(&list_cards_as(user_type).await?);
    }
    Ok(())
}

fn identity_only(listing: &serde_json::Value) {
    let items = listing["data"]
        .as_array()
        .or_else(|| listing.as_array())
        .cloned()
        .unwrap_or_default();
    assert!(!items.is_empty(), "the enabled agents are still listed");
    for card in &items {
        assert!(card["name"].is_string() && card["description"].is_string());
        let uris: Vec<&str> = card["capabilities"]["extensions"]
            .as_array()
            .map(|exts| exts.iter().filter_map(|e| e["uri"].as_str()).collect())
            .unwrap_or_default();
        assert_eq!(
            uris,
            ["systemprompt:agent-identity"],
            "no system instructions, runtime status or MCP list reaches a non-administrator: {card}"
        );
    }
}

#[test]
fn no_configured_mcp_servers_yields_no_extension() {
    assert!(
        create_mcp_extensions_from_config(&[], "http://api.test").is_empty(),
        "an agent with no MCP servers advertises no MCP extension"
    );
}

#[test]
fn configured_mcp_servers_are_advertised_with_gateway_relative_endpoints() {
    let extensions = create_mcp_extensions_from_config(
        &["alpha".to_owned(), "beta".to_owned()],
        "http://api.test",
    );

    assert_eq!(extensions.len(), 1, "servers collapse into one extension");
    let ext = &extensions[0];
    assert_eq!(ext.uri, "systemprompt:mcp-tools");
    assert_eq!(ext.required, Some(true));
    let params = ext.params.as_ref().expect("the extension carries params");
    let servers = params["servers"]
        .as_array()
        .expect("servers is an array of metadata");
    assert_eq!(servers.len(), 2);
    assert_eq!(
        servers[0]["endpoint"].as_str(),
        Some("http://api.test/api/v1/mcp/alpha/mcp"),
        "endpoints are synthesised from the API base url, never configured"
    );
    assert_eq!(servers[1]["name"].as_str(), Some("beta"));
    assert!(
        params["supported_protocols"]
            .as_array()
            .is_some_and(|p| !p.is_empty()),
        "the advertised protocol list must not be empty"
    );
}

const TWO_AGENTS: &str = r#"agents:
  a_secondary:
    name: a_secondary
    port: 9322
    endpoint: /api/v1/agents/a_secondary/
    enabled: true
    dev_only: false
    is_primary: false
    default: false
    tags: []
    card:
      protocolVersion: 0.3.0
      name: a_secondary
      displayName: Secondary Agent
      description: Secondary registry fixture
      version: 1.0.0
      preferredTransport: JSONRPC
      capabilities: { streaming: true, pushNotifications: false }
      defaultInputModes: [text/plain]
      defaultOutputModes: [text/plain]
    metadata:
      systemPrompt: Secondary.
      mcpServers: { source: explicit }
      skills: { source: explicit }
      toolModelOverrides: {}
    oauth: { required: false, scopes: [], audience: a2a }
  z_default:
    name: z_default
    port: 9321
    endpoint: /api/v1/agents/z_default/
    enabled: true
    dev_only: false
    is_primary: true
    default: true
    tags: []
    card:
      protocolVersion: 0.3.0
      name: z_default
      displayName: Default Agent
      description: Default registry fixture
      version: 1.0.0
      preferredTransport: JSONRPC
      capabilities: { streaming: true, pushNotifications: false }
      defaultInputModes: [text/plain]
      defaultOutputModes: [text/plain]
    metadata:
      systemPrompt: Default.
      mcpServers: { source: explicit, include: [fixture_tools] }
      skills: { source: explicit }
      toolModelOverrides: {}
    oauth: { required: false, scopes: [], audience: a2a }
settings:
  agent_port_range: [9000, 9999]
  mcp_port_range: [5000, 5999]
"#;

fn service_status(card: &serde_json::Value) -> &serde_json::Value {
    card["capabilities"]["extensions"]
        .as_array()
        .expect("card extensions")
        .iter()
        .find(|extension| extension["uri"] == "systemprompt:service-status")
        .and_then(|extension| extension.get("params"))
        .expect("service status extension")
}

#[tokio::test]
async fn multi_agent_registry_sorts_default_first_and_retains_runtime_and_mcp_metadata()
-> anyhow::Result<()> {
    let boot = systemprompt_test_fixtures::init_isolated_bootstrap(
        "https://registry.example.test",
        TWO_AGENTS,
    );
    let ctx = test_app_context_on(&boot).await;
    seed_running_service(&ctx, "a_secondary", "agent", 9322).await?;
    let app = crate::common::mounted_set(&ctx, registry_routes()).layer(Extension(
        request_context("registry_order").with_user_type(UserType::Admin),
    ));
    let response = app.oneshot(empty_get("/")).await?;
    let (status, body) = body_to_string(response).await?;
    assert_eq!(status.as_u16(), 200, "{body}");
    let listing: serde_json::Value = serde_json::from_str(&body)?;
    let cards = listing["data"].as_array().expect("registry cards");
    assert_eq!(cards.len(), 2, "{listing}");
    assert_eq!(cards[0]["name"], "z_default");
    assert_eq!(service_status(&cards[0])["default"], true);
    assert_eq!(service_status(&cards[0])["status"], "NotStarted");
    assert_eq!(service_status(&cards[1])["default"], false);
    assert_eq!(service_status(&cards[1])["status"], "running");
    assert_eq!(service_status(&cards[1])["port"], 9322);
    let mcp = cards[0]["capabilities"]["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|extension| extension["uri"] == "systemprompt:mcp-tools")
        .expect("configured MCP metadata");
    assert_eq!(mcp["params"]["servers"][0]["name"], "fixture_tools");
    assert_eq!(
        mcp["params"]["servers"][0]["endpoint"],
        "http://127.0.0.1/api/v1/mcp/fixture_tools/mcp"
    );
    Ok(())
}

#[tokio::test]
async fn registry_preserves_configured_cards_with_unknown_status_when_database_is_unavailable()
-> anyhow::Result<()> {
    let boot = systemprompt_test_fixtures::init_isolated_bootstrap(
        "https://registry.example.test",
        TWO_AGENTS,
    );
    let ctx = test_app_context_on(&boot).await;
    ctx.db_pool().pool().close().await;
    ctx.db_pool().write_pool().close().await;

    let app = crate::common::mounted_set(&ctx, registry_routes()).layer(Extension(
        request_context("registry_db_fault").with_user_type(UserType::Admin),
    ));
    let response = app.oneshot(empty_get("/")).await?;
    let (status, body) = body_to_string(response).await?;
    assert_eq!(status.as_u16(), 200, "{body}");
    let listing: serde_json::Value = serde_json::from_str(&body)?;
    let cards = listing["data"].as_array().expect("registry cards");
    assert_eq!(
        cards.len(),
        2,
        "database failure cannot erase configured agents"
    );
    assert!(
        cards
            .iter()
            .all(|card| service_status(card)["status"] == "Unknown"),
        "each card reports unavailable runtime state explicitly: {listing}"
    );
    assert_eq!(cards[0]["name"], "z_default");
    Ok(())
}
