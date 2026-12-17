//! Unit tests for McpClientHandler and HttpClientWithContext constructors.

use systemprompt_identifiers::{Actor, AgentName, ContextId, SessionId, TraceId, UserId};
use systemprompt_mcp::services::client::{HttpClientWithContext, rewrite_url_for_internal_use};
use systemprompt_models::RequestContext;

fn sample_request_context() -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("test").expect("valid AgentName"),
        Actor::user(UserId::new("00000000-0000-4000-8000-000000000001")),
    )
}

#[test]
fn http_client_with_context_new_returns_clonable_value() {
    let client = HttpClientWithContext::new(
        sample_request_context(),
        systemprompt_mcp::services::client::McpClientLimits::default(),
    )
    .expect("guarded client");
    let cloned = client.clone();
    let _ = format!("{cloned:?}");
}

#[test]
fn rewrite_url_for_internal_use_swaps_only_the_external_origin() {
    let config = systemprompt_test_fixtures::test_config_with(|c| {
        c.api_external_url = "https://public.example.invalid".to_owned();
        c.api_server_url = "https://public.example.invalid".to_owned();
        c.api_internal_url = "http://127.0.0.1:8080".to_owned();
    });
    assert_eq!(
        rewrite_url_for_internal_use("https://public.example.invalid/mcp", &config),
        "http://127.0.0.1:8080/mcp"
    );
    let gateway = systemprompt_test_fixtures::test_config_with(|c| {
        c.role = systemprompt_manifest::profile::NodeRole::Gateway;
        c.api_external_url = "https://public.example.invalid".to_owned();
        c.api_internal_url = "http://127.0.0.1:8080".to_owned();
    });
    assert_eq!(
        rewrite_url_for_internal_use("https://public.example.invalid/mcp", &gateway),
        "https://public.example.invalid/mcp",
        "a gateway mounts no MCP routes, so it must not send MCP traffic to itself"
    );
    let foreign = "http://example.com/mcp";
    assert_eq!(rewrite_url_for_internal_use(foreign, &config), foreign);
}
