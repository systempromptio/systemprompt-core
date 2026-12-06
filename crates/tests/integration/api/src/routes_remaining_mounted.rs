//! The member route sets that replaced the server's last hand mounts, on the
//! real router of the reference composition.
//!
//! The scheduler's admin routes: a signed-in caller who is not an
//! administrator is refused `403` on the CLI, the services status and the
//! services refresh, and the refresh that asks for a restart schedules none;
//! an administrator reaches the status and the refresh; the CLI draws on the
//! one `admin` budget the API keys draw on. The proxies: one caller's requests
//! across both agent proxy routes draw one `agents` budget, and across the
//! three MCP proxy routes one `mcp` budget, so once it is spent the next
//! request is answered `429` whichever route it hits. The bridge document:
//! a composition without `gateway-http` answers `404` at
//! `/.well-known/systemprompt-bridge` and no handler answers it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use systemprompt_api::services::server::{ReadinessState, setup_api_server};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{ExtensionId, JwtToken};
use systemprompt_manifest::profile::{NodeRole, RateLimitsConfig};
use systemprompt_models::modules::ApiPaths;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, ensure_test_bootstrap, fixture_app_context_with_extensions,
    fixture_config, seed_admin_credential, seed_bridge_credential, test_db_pool,
};
use tower::ServiceExt;

const API_KEYS: &str = "/api/v1/admin/api-keys";
const CLI: &str = "/api/v1/admin/cli";
const STATUS: &str = "/api/v1/admin/services/status";
const RESTART: &str = "/api/v1/admin/services/refresh?restart=true";
const REFRESH: &str = "/api/v1/admin/services/refresh";

struct Node {
    pool: DbPool,
    ctx: Arc<AppContext>,
    router: Router,
}

async fn node(limits: RateLimitsConfig) -> Result<Node> {
    node_without(limits, &[]).await
}

async fn node_without(limits: RateLimitsConfig, disabled: &[ExtensionId]) -> Result<Node> {
    let bootstrap = ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let mut config = fixture_config(&bootstrap.database_url);
    config.role = NodeRole::All;
    config.rate_limits = limits;
    config.trusted_proxies = Vec::new();
    let ctx =
        fixture_app_context_with_extensions(config, super::common::reference_admitted(disabled)?)
            .await?;
    let router = setup_api_server(
        &ctx,
        systemprompt_api::services::server::routes::Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        None,
        &Arc::new(ReadinessState::new()),
    )
    .map_err(|e| anyhow::anyhow!("setup_api_server failed: {e}"))?;
    Ok(Node { pool, ctx, router })
}

fn spent() -> RateLimitsConfig {
    let mut limits = RateLimitsConfig::testing();
    limits.burst_multiplier = 1;
    limits.agents_per_second = 5;
    limits.mcp_per_second = 5;
    limits
}

const CLI_BODY: &str = r#"{"args":["status"],"timeout_secs":1}"#;
const A2A_BODY: &str = concat!(
    r#"{"jsonrpc":"2.0","id":1,"method":"message/send","#,
    r#""params":{"message":{"contextId":"0b6f9f0e-6c1a-4f4e-9d55-3a1f7c2d8e41"}}}"#
);

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    bearer: Option<&JwtToken>,
    peer: &str,
) -> Result<StatusCode> {
    call_with(app, method, uri, bearer, peer, CLI_BODY).await
}

async fn call_with(
    app: &Router,
    method: Method,
    uri: &str,
    bearer: Option<&JwtToken>,
    peer: &str,
    body: &'static str,
) -> Result<StatusCode> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(bearer) = bearer {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {}", bearer.as_str()));
    }
    let mut request = builder.body(Body::from(body))?;
    request
        .extensions_mut()
        .insert(ConnectInfo(peer.parse::<SocketAddr>()?));
    Ok(app.clone().oneshot(request).await?.status())
}

async fn spend(
    app: &Router,
    routes: &[(Method, &str)],
    bearer: Option<&JwtToken>,
    peer: &str,
    body: &'static str,
) -> Result<usize> {
    for attempt in 0..400 {
        let (method, uri) = &routes[attempt % routes.len()];
        let status = call_with(app, method.clone(), uri, bearer, peer, body).await?;
        if status == StatusCode::TOO_MANY_REQUESTS {
            return Ok(attempt % routes.len());
        }
    }
    anyhow::bail!("the budget was never spent across {routes:?}")
}

#[tokio::test]
async fn a_non_admin_is_refused_the_scheduler_routes_and_no_restart_is_scheduled() -> Result<()> {
    let node = node(RateLimitsConfig::disabled()).await?;
    let user = seed_bridge_credential(&node.pool, "scheduler-member").await?;
    for (method, uri) in [
        (Method::POST, RESTART),
        (Method::POST, REFRESH),
        (Method::GET, STATUS),
        (Method::POST, CLI),
    ] {
        let status = call(
            &node.router,
            method.clone(),
            uri,
            Some(&user.jwt),
            "203.0.113.41:40000",
        )
        .await?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let bounced = tokio::time::timeout(
        Duration::from_millis(500),
        node.ctx.shutdown_request().requested(),
    )
    .await;
    assert!(
        bounced.is_err(),
        "a refused restart request schedules no restart"
    );
    Ok(())
}

#[tokio::test]
async fn an_admin_reaches_the_services_status_and_refresh_through_the_scheduler() -> Result<()> {
    let node = node(RateLimitsConfig::disabled()).await?;
    let admin = seed_admin_credential(&node.pool, "scheduler-admin").await?;
    for (method, uri) in [(Method::GET, STATUS), (Method::POST, REFRESH)] {
        let status = call(
            &node.router,
            method.clone(),
            uri,
            Some(&admin.jwt),
            "203.0.113.42:40000",
        )
        .await?;
        assert_eq!(status, StatusCode::OK, "{method} {uri}");
    }
    Ok(())
}

#[tokio::test]
async fn the_admin_cli_draws_on_the_budget_the_api_keys_spent() -> Result<()> {
    let node = node(spent()).await?;
    let admin = seed_admin_credential(&node.pool, "scheduler-budget").await?;
    spend(
        &node.router,
        &[(Method::GET, API_KEYS)],
        Some(&admin.jwt),
        "203.0.113.43:40000",
        CLI_BODY,
    )
    .await?;
    for (method, uri) in [(Method::POST, CLI), (Method::GET, STATUS)] {
        let status = call(
            &node.router,
            method.clone(),
            uri,
            Some(&admin.jwt),
            "203.0.113.43:40000",
        )
        .await?;
        assert_eq!(
            status,
            StatusCode::TOO_MANY_REQUESTS,
            "{method} {uri} draws on the admin budget the API keys spent"
        );
    }
    Ok(())
}

#[tokio::test]
async fn one_caller_draws_one_agents_budget_across_both_proxy_routes() -> Result<()> {
    let node = node(spent()).await?;
    let caller = seed_admin_credential(&node.pool, "agents-proxy-budget").await?;
    let routes = [
        (Method::POST, "/api/v1/agents/budget-probe"),
        (Method::POST, "/api/v1/agents/budget-probe/tasks"),
    ];
    let limited = spend(
        &node.router,
        &routes,
        Some(&caller.jwt),
        "203.0.113.44:40000",
        A2A_BODY,
    )
    .await?;
    let (method, uri) = &routes[(limited + 1) % routes.len()];
    let status = call_with(
        &node.router,
        method.clone(),
        uri,
        Some(&caller.jwt),
        "203.0.113.44:40000",
        A2A_BODY,
    )
    .await?;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "{method} {uri} draws on the agents budget the other proxy route spent"
    );
    Ok(())
}

#[tokio::test]
async fn one_caller_draws_one_mcp_budget_across_the_proxy_routes() -> Result<()> {
    let node = node(spent()).await?;
    let routes = [
        (
            Method::GET,
            "/api/v1/mcp/budget-probe/mcp/.well-known/oauth-protected-resource",
        ),
        (
            Method::GET,
            "/api/v1/mcp/budget-probe/mcp/.well-known/oauth-authorization-server",
        ),
        (Method::POST, "/api/v1/mcp/budget-probe/mcp"),
    ];
    let peer = "203.0.113.45:40000";
    let limited = spend(&node.router, &routes, None, peer, CLI_BODY).await?;
    for offset in 1..routes.len() {
        let (method, uri) = &routes[(limited + offset) % routes.len()];
        let status = call(&node.router, method.clone(), uri, None, peer).await?;
        assert_eq!(
            status,
            StatusCode::TOO_MANY_REQUESTS,
            "{method} {uri} draws on the mcp budget another proxy route spent"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_composition_without_gateway_http_answers_404_at_the_bridge_document() -> Result<()> {
    let node = node_without(
        RateLimitsConfig::disabled(),
        &[ExtensionId::new("gateway-http")],
    )
    .await?;
    let mut request = Request::builder()
        .method(Method::GET)
        .uri(ApiPaths::WELLKNOWN_BRIDGE)
        .header(header::HOST, "127.0.0.1")
        .body(Body::empty())?;
    request
        .extensions_mut()
        .insert(ConnectInfo("203.0.113.46:40000".parse::<SocketAddr>()?));
    let response = node.router.clone().oneshot(request).await?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX).await?;
    assert!(
        !String::from_utf8_lossy(&body).contains("bridge_instance_not_configured"),
        "no bridge handler answers without gateway-http"
    );
    Ok(())
}
