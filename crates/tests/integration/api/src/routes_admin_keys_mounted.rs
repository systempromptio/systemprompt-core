//! The admin API-key routes on the real router, mounted from the
//! `identity-http` route set beside the scheduler's admin services set: a
//! signed-in caller who is not an administrator is refused `403` on every
//! API-key route, and the API-key set and the services set draw on one shared
//! `admin` budget, so a caller who exhausts it through the API keys is
//! answered `429` by the services status as well.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use systemprompt_api::services::server::{ReadinessState, setup_api_server};
use systemprompt_database::DbPool;
use systemprompt_identifiers::JwtToken;
use systemprompt_manifest::profile::{NodeRole, RateLimitsConfig};
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, fixture_app_context_with_extensions, fixture_config,
    seed_admin_credential, seed_bridge_credential, test_db_pool,
};
use tower::ServiceExt;

const API_KEYS: &str = "/api/v1/admin/api-keys";
const SERVICES_STATUS: &str = "/api/v1/admin/services/status";

async fn node(limits: RateLimitsConfig) -> Result<(DbPool, Router)> {
    let bootstrap = ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let mut config = fixture_config(&bootstrap.database_url);
    config.role = NodeRole::All;
    config.rate_limits = limits;
    config.trusted_proxies = Vec::new();
    let ctx = fixture_app_context_with_extensions(config, super::common::reference_admitted(&[])?)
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
    Ok((pool, router))
}

async fn call(app: &Router, method: Method, uri: &str, bearer: &JwtToken) -> Result<StatusCode> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, format!("Bearer {}", bearer.as_str()))
        .body(Body::from(r#"{"name":"mounted"}"#))?;
    request
        .extensions_mut()
        .insert(ConnectInfo("203.0.113.31:40000".parse::<SocketAddr>()?));
    Ok(app.clone().oneshot(request).await?.status())
}

#[tokio::test]
async fn a_non_admin_is_refused_every_api_key_route() -> Result<()> {
    let (pool, app) = node(RateLimitsConfig::disabled()).await?;
    let user = seed_bridge_credential(&pool, "api-keys-member").await?;
    for (method, uri) in [
        (Method::GET, API_KEYS.to_owned()),
        (Method::POST, API_KEYS.to_owned()),
        (Method::DELETE, format!("{API_KEYS}/key_absent")),
    ] {
        let status = call(&app, method.clone(), &uri, &user.jwt).await?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    Ok(())
}

#[tokio::test]
async fn the_api_keys_and_the_admin_router_share_one_admin_budget() -> Result<()> {
    let mut limits = RateLimitsConfig::testing();
    limits.burst_multiplier = 1;
    let (pool, app) = node(limits).await?;
    let admin = seed_admin_credential(&pool, "api-keys-budget").await?;

    let mut limited = false;
    for _ in 0..40 {
        let status = call(&app, Method::GET, API_KEYS, &admin.jwt).await?;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
        assert_eq!(status, StatusCode::OK, "the admin lists their keys");
    }
    assert!(limited, "the API-key routes answer under the admin budget");

    let status = call(&app, Method::GET, SERVICES_STATUS, &admin.jwt).await?;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "the services status draws on the budget the API keys exhausted"
    );
    Ok(())
}
