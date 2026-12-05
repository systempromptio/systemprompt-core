use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use serde_json::Value;
use systemprompt_agent_entry::http::agent_cards::{self, AgentCardsState};
use systemprompt_test_fixtures::{fixture_app_context_on_bootstrap, init_isolated_bootstrap};
use tower::ServiceExt;

use systemprompt_test_fixtures::a2a_schema;

fn cards_router(ctx: &systemprompt_runtime::AppContext) -> axum::Router {
    let resolved = ctx.kernel().resolved();
    agent_cards::router(AgentCardsState {
        services: resolved.get().expect("the services view is seeded"),
        site: resolved
            .get()
            .expect("the agent member provides the card site"),
    })
}

const SERVICES: &str = r#"agents:
  configured_agent:
    name: configured_agent
    port: 9461
    endpoint: /api/v1/agents/configured_agent/
    enabled: true
    dev_only: false
    is_primary: true
    default: true
    tags: [governance]
    card:
      protocolVersion: "1.0"
      name: Configured Agent
      displayName: Configured Agent
      description: Governed configured agent
      version: 2.1.0
      preferredTransport: HTTP+JSON
      capabilities:
        streaming: true
        pushNotifications: true
      defaultInputModes: [text/plain]
      defaultOutputModes: [application/json]
    metadata:
      systemPrompt: Follow configured policy.
      mcpServers:
        source: explicit
      skills:
        source: explicit
      provider: anthropic
      model: governed-model
      toolModelOverrides: {}
    oauth:
      required: false
      scopes: []
      audience: a2a
  disabled_agent:
    name: disabled_agent
    port: 9462
    endpoint: /api/v1/agents/disabled_agent/
    enabled: false
    dev_only: false
    is_primary: false
    default: false
    tags: [governance]
    card:
      protocolVersion: "1.0"
      name: Disabled Agent
      displayName: Disabled Agent
      description: Governed configured agent
      version: 2.1.0
      preferredTransport: HTTP+JSON
      capabilities:
        streaming: true
        pushNotifications: true
      defaultInputModes: [text/plain]
      defaultOutputModes: [application/json]
    metadata:
      systemPrompt: Disabled policy.
      mcpServers:
        source: explicit
      skills:
        source: explicit
      provider: anthropic
      model: governed-model
      toolModelOverrides: {}
    oauth:
      required: false
      scopes: []
      audience: a2a
"#;

async fn get(app: &axum::Router, uri: &str) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[tokio::test]
async fn configured_default_named_and_list_cards_share_the_public_agent_contract() {
    let boot = init_isolated_bootstrap("https://agents.example.test/base", SERVICES);
    let ctx = fixture_app_context_on_bootstrap(
        &boot,
        boot.boot_config().as_ref().clone(),
        systemprompt_test_fixtures::fixture_admitted(),
    )
    .await
    .unwrap();
    let app = cards_router(&ctx);

    let (default_status, default) = get(&app, "/.well-known/agent-card.json").await;
    let (named_status, named) = get(&app, "/.well-known/agent-cards/configured_agent.json").await;
    let (list_status, list) = get(&app, "/.well-known/agent-cards").await;

    assert_eq!(default_status, StatusCode::OK);
    assert_eq!(named_status, StatusCode::OK);
    assert_eq!(list_status, StatusCode::OK);
    assert_eq!(default, named);
    assert_eq!(list.as_array().unwrap(), std::slice::from_ref(&named));
    assert_eq!(named["name"], "configured_agent");
    assert_eq!(named["description"], "Governed configured agent");
    assert_eq!(named["version"], "2.1.0");
    assert_eq!(
        named["supportedInterfaces"][0]["protocolBinding"],
        "HTTP+JSON"
    );
    assert_eq!(named["supportedInterfaces"][0]["protocolVersion"], "1.0");
    a2a_schema::assert_valid("AgentCard", &named);
    assert_eq!(
        named["supportedInterfaces"][0]["url"],
        "https://agents.example.test/base/api/v1/agents/configured_agent"
    );
    assert_eq!(named["capabilities"]["streaming"], true);
    assert_eq!(named["capabilities"]["pushNotifications"], true);
    assert_eq!(
        named["defaultInputModes"],
        serde_json::json!(["text/plain"])
    );
    assert_eq!(
        named["defaultOutputModes"],
        serde_json::json!(["application/json"])
    );
    let extensions = named["capabilities"]["extensions"].as_array().unwrap();
    assert!(extensions.iter().any(|item| {
        item["uri"] == "systemprompt:agent-identity" && item["params"]["name"] == "configured_agent"
    }));
    let uris: Vec<&str> = extensions
        .iter()
        .filter_map(|item| item["uri"].as_str())
        .collect();
    assert_eq!(
        uris,
        ["systemprompt:agent-identity"],
        "no system instructions, runtime status or MCP list on a public card"
    );
    assert!(
        !serde_json::to_string(&list)
            .unwrap()
            .contains("Follow configured policy."),
        "the system prompt is never served on a well-known path"
    );

    let (disabled_status, _) = get(&app, "/.well-known/agent-cards/disabled_agent.json").await;
    assert_eq!(
        disabled_status,
        StatusCode::NOT_FOUND,
        "a disabled agent is not found by name"
    );
}
