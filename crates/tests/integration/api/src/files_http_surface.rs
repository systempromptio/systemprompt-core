//! The routes the `files-http` member's surface builds, on the real router
//! the API mount layers. Unauthenticated, documents, live pages, folders,
//! uploads and issues answer 401 at their gates; the public-link open reaches
//! its own handler, whose refusal page only it produces. With `files-http`
//! disabled none of them is mounted and each answers 404 without that page.
//! Through the enumerating mount of the folder route set itself, a cross-site
//! cookie request to a stepped-up folder route gets the same-origin `403`
//! before the step-up's `401`. Through the enumerating mount of the live-page
//! set, a body one byte over its 4 MiB named limit answers `413`.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use systemprompt_api::services::server::{ReadinessState, setup_api_server};
use systemprompt_files_entry::http::documents::folders_routes;
use systemprompt_files_entry::http::live_pages::live_pages_routes;
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::profile::{RateLimitsConfig, UiSessionConfig};
use systemprompt_security::http::EdgeConfigView;
use systemprompt_test_fixtures::{ensure_test_bootstrap, fixture_config};
use tower::ServiceExt;

use super::common::{request_context, setup_ctx};
use super::served_set::served_set;

const UNAVAILABLE: &str = "This link is unavailable";
const SITE: &str = "https://site.example";

const GATED: [&str; 6] = [
    "/api/v1/documents",
    "/api/v1/documents/live-pages/00000000-0000-4000-8000-000000000000/manifest",
    "/api/v1/document-folders",
    "/api/v1/uploads/00000000-0000-4000-8000-000000000000",
    "/api/v1/issues",
    "/api/v1/issues/admin",
];

async fn router(disabled: &[ExtensionId]) -> Result<Router> {
    let bootstrap = ensure_test_bootstrap();
    let mut config = fixture_config(&bootstrap.database_url);
    config.rate_limits = RateLimitsConfig::disabled();
    config.trusted_proxies = Vec::new();
    let ctx = systemprompt_test_fixtures::fixture_app_context_with_extensions(
        config,
        super::common::reference_admitted(disabled)?,
    )
    .await?;
    setup_api_server(
        &ctx,
        systemprompt_api::services::server::routes::Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        None,
        &Arc::new(ReadinessState::new()),
    )
    .map_err(|e| anyhow::anyhow!("setup_api_server failed: {e}"))
}

async fn get(app: &Router, uri: &str) -> Result<(StatusCode, String)> {
    let mut req = Request::builder()
        .method("GET")
        .uri(uri)
        .header(header::HOST, "127.0.0.1")
        .header(header::USER_AGENT, "files-http-surface-test/1.0")
        .body(Body::empty())?;
    req.extensions_mut()
        .insert(ConnectInfo("203.0.113.9:40000".parse::<SocketAddr>()?));
    let resp = app.clone().oneshot(req).await?;
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024).await?;
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

#[tokio::test]
async fn the_files_routes_refuse_an_anonymous_caller_at_their_gates() -> Result<()> {
    let app = router(&[]).await?;
    for uri in GATED {
        let (status, body) = get(&app, uri).await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}: {body}");
    }
    let (status, body) = get(&app, "/s/not-a-link").await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(body.contains(UNAVAILABLE), "{body}");
    Ok(())
}

#[tokio::test]
async fn disabling_files_http_unmounts_every_files_route() -> Result<()> {
    let app = router(&[ExtensionId::new("files-http")]).await?;
    for uri in GATED {
        let (status, body) = get(&app, uri).await?;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {body}");
    }
    let (status, body) = get(&app, "/s/not-a-link").await?;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(!body.contains(UNAVAILABLE), "{body}");
    Ok(())
}

fn stale_cookie_delete(fetch_site: &'static str, origin: &str) -> Result<Request<Body>> {
    let mut req = Request::builder()
        .method(Method::DELETE)
        .uri("/00000000-0000-4000-8000-000000000000")
        .header("sec-fetch-site", fetch_site)
        .header(header::ORIGIN, origin)
        .body(Body::empty())?;
    req.extensions_mut().insert(Arc::new(EdgeConfigView {
        api_external_url: SITE.to_owned(),
        advertise_url: None,
        trusted_proxies: Vec::new(),
    }));
    Ok(req)
}

#[tokio::test]
async fn a_cross_site_cookie_request_to_a_stepped_up_folder_route_gets_the_same_origin_refusal()
-> Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let max_age = UiSessionConfig::default().step_up_max_age_secs;
    let stale = request_context("00000000-0000-4000-8000-000000000001")
        .with_browser_session()
        .with_cookie_transport()
        .with_ui_session(chrono::Utc::now().timestamp() - (max_age + 60));
    let folders = served_set(&ctx, folders_routes(), stale);
    let refused = folders
        .clone()
        .oneshot(stale_cookie_delete(
            "cross-site",
            "https://elsewhere.example",
        )?)
        .await?;
    assert_eq!(
        refused.status(),
        StatusCode::FORBIDDEN,
        "the same-origin scope answers before the step-up"
    );
    let challenged = folders
        .oneshot(stale_cookie_delete("same-origin", SITE)?)
        .await?;
    assert_eq!(
        challenged.status(),
        StatusCode::UNAUTHORIZED,
        "negative control: a same-origin request meets the step-up's challenge"
    );
    Ok(())
}

const LIVE_PAGE_BODY_LIMIT: usize = 4 * 1024 * 1024;

#[tokio::test]
async fn a_live_page_body_over_its_named_limit_is_refused_413() -> Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let caller = request_context("00000000-0000-4000-8000-000000000002").with_browser_session();
    let app = served_set(&ctx, live_pages_routes(), caller);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/00000000-0000-4000-8000-000000000000/mcp/call")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, LIVE_PAGE_BODY_LIMIT + 1)
        .body(Body::from(vec![b' '; LIVE_PAGE_BODY_LIMIT + 1]))?;
    let resp = app.oneshot(req).await?;
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    Ok(())
}
