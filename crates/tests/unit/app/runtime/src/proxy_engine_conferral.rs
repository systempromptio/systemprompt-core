//! The kernel seeds the two proxy engine handles sealed, each recorded under
//! its own conferral row and read only by the core member that serves its
//! proxy; a handle no engine was bound to answers 503.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use http::StatusCode;
use systemprompt_extension::StandingTag;
use systemprompt_extension::reserved::{AGENT_PROXY_ROW, ConferralName, MCP_PROXY_ROW};
use systemprompt_extension::router::{AgentProxyEngine, McpProxyEngine, ProxyEngine};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::late_pair;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_database_url};

async fn context() -> Arc<AppContext> {
    ensure_test_bootstrap();
    systemprompt_test_fixtures::test_app_context(&test_database_url()).await
}

fn conferred_on_alone<T: Clone + Send + Sync + 'static>(
    ctx: &AppContext,
    row: ConferralName,
    holder: &str,
) {
    let state = ctx.kernel().state();
    assert!(state.is_sealed::<T>(), "{holder}");
    let conferred = state.conferral_of::<T>().expect("recorded under its row");
    assert_eq!(conferred.row, row.as_str());
    assert_eq!(conferred.holder.as_str(), holder);
    let reads = |owner: &str, standing| {
        ctx.kernel()
            .route_scoped(&ExtensionId::new(owner), standing, &[])
            .get::<T>()
            .is_ok()
    };
    assert!(reads(holder, StandingTag::Core));
    assert!(!reads(holder, StandingTag::Install));
    for other in ["agent-http", "mcp-http", "gateway-http", "identity-http"] {
        if other != holder {
            assert!(
                !reads(other, StandingTag::Core),
                "{other} reads {holder}'s engine"
            );
        }
    }
    assert!(ctx.kernel().runtime_state().find::<T>().is_none());
}

#[tokio::test]
async fn each_proxy_engine_is_conferred_on_the_member_serving_its_proxy_alone() {
    let ctx = context().await;
    conferred_on_alone::<AgentProxyEngine>(&ctx, AGENT_PROXY_ROW, "agent-http");
    conferred_on_alone::<McpProxyEngine>(&ctx, MCP_PROXY_ROW, "mcp-http");
}

#[tokio::test]
async fn an_unbound_proxy_engine_answers_service_unavailable() {
    let (cell, _binder) = late_pair::<dyn ProxyEngine>();
    let response = AgentProxyEngine::new(cell)
        .forward(
            "an-agent".to_owned(),
            String::new(),
            Request::new(Body::empty()),
        )
        .await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let (cell, _binder) = late_pair::<dyn ProxyEngine>();
    let response = McpProxyEngine::new(cell)
        .forward(
            "a-server".to_owned(),
            "mcp".to_owned(),
            Request::new(Body::empty()),
        )
        .await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}
