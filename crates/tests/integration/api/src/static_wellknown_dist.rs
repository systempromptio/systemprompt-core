//! `/.well-known/*` files in the web dist on the full `setup_api_server`
//! router: a file a member publishes there (`security.txt`) is served as
//! static content, a route the kernel mounts under `/.well-known/` keeps
//! precedence over a dist file of the same name, and a well-known path with
//! no dist file keeps the JSON 404.

use std::net::SocketAddr;
use std::sync::Arc;
use systemprompt_test_fixtures::AppContextSeeds as _;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use systemprompt_api::services::static_content::fallback::well_known_dist_file;
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, fixture_admitted_of, fixture_app_context_with_extensions,
    fixture_config, fixture_core_members,
};
use tempfile::TempDir;
use tower::ServiceExt;

const SECURITY_TXT: &str = "security-wellknown-dist-probe.txt";
const SECURITY_BODY: &str = "Contact: mailto:security@example.test\n";
const DIST_SHADOW: &str = "FROM-DIST-NOT-THE-KERNEL";

async fn full_router() -> anyhow::Result<(Router, std::path::PathBuf)> {
    let bootstrap = ensure_test_bootstrap();
    let ctx = fixture_app_context_with_extensions(
        fixture_config(&bootstrap.database_url),
        fixture_admitted_of(fixture_core_members()),
    )
    .await?;
    let well_known = ctx.app_paths().web().dist().join(".well-known");
    std::fs::create_dir_all(&well_known)?;
    let router = systemprompt_api::services::server::setup_api_server(
        &ctx,
        systemprompt_api::services::server::routes::Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        None,
        &Arc::new(systemprompt_api::services::server::ReadinessState::new()),
    )
    .map_err(|e| anyhow::anyhow!("setup_api_server failed: {e}"))?;
    Ok((router, well_known))
}

async fn get(router: &Router, uri: &str) -> (StatusCode, Option<String>, String) {
    let mut request = Request::get(uri)
        .header(header::HOST, "127.0.0.1")
        .body(Body::empty())
        .expect("request build");
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4101))));
    let response = router.clone().oneshot(request).await.expect("infallible");
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body");
    (
        status,
        content_type,
        String::from_utf8_lossy(&body).into_owned(),
    )
}

#[tokio::test]
async fn a_well_known_file_in_the_dist_is_served() -> anyhow::Result<()> {
    let (router, well_known) = full_router().await?;
    std::fs::write(well_known.join(SECURITY_TXT), SECURITY_BODY)?;

    let (status, _content_type, body) = get(&router, &format!("/.well-known/{SECURITY_TXT}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, SECURITY_BODY);
    Ok(())
}

#[tokio::test]
async fn a_kernel_well_known_route_keeps_precedence_over_a_dist_file() -> anyhow::Result<()> {
    let (router, well_known) = full_router().await?;
    std::fs::write(well_known.join("assetlinks.json"), DIST_SHADOW)?;
    std::fs::write(well_known.join("oauth-authorization-server"), DIST_SHADOW)?;

    let (_status, content_type, body) = get(&router, "/.well-known/assetlinks.json").await;
    assert!(
        !body.contains(DIST_SHADOW),
        "the kernel route answers: {body}"
    );
    assert!(
        content_type.is_some_and(|value| value.starts_with("application/json")),
        "the kernel answer is JSON"
    );

    let (status, _content_type, body) =
        get(&router, "/.well-known/oauth-authorization-server").await;
    assert!(status.is_success(), "{status}: {body}");
    assert!(
        !body.contains(DIST_SHADOW),
        "the kernel route answers: {body}"
    );
    Ok(())
}

#[tokio::test]
async fn a_well_known_path_without_a_dist_file_is_the_json_404() -> anyhow::Result<()> {
    let (router, _well_known) = full_router().await?;
    let (status, content_type, _body) =
        get(&router, "/.well-known/no-such-wellknown-dist-file.txt").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        content_type.is_some_and(|value| value.starts_with("application/json")),
        "the miss is the API JSON 404"
    );
    Ok(())
}

#[test]
fn well_known_dist_file_admits_only_files_under_well_known() -> anyhow::Result<()> {
    let dist = TempDir::new()?;
    let well_known = dist.path().join(".well-known");
    std::fs::create_dir_all(well_known.join("nested"))?;
    std::fs::write(well_known.join("security.txt"), "x")?;
    std::fs::write(well_known.join("nested/file.txt"), "x")?;
    std::fs::write(dist.path().join("secret.txt"), "x")?;

    assert!(well_known_dist_file(
        dist.path(),
        "/.well-known/security.txt"
    ));
    assert!(well_known_dist_file(
        dist.path(),
        "/.well-known/nested/file.txt"
    ));
    assert!(!well_known_dist_file(dist.path(), "/.well-known/nested"));
    assert!(!well_known_dist_file(dist.path(), "/.well-known/"));
    assert!(!well_known_dist_file(dist.path(), "/.well-known"));
    assert!(!well_known_dist_file(
        dist.path(),
        "/.well-known/../secret.txt"
    ));
    assert!(!well_known_dist_file(
        dist.path(),
        "/.well-known/missing.txt"
    ));
    assert!(!well_known_dist_file(dist.path(), "/security.txt"));
    Ok(())
}
