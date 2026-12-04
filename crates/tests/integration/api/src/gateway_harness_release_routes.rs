//! `/harness/latest` and `/harness/download/{platform}` mounted beside the
//! bridge feed and driven against a stub GitHub: the same gateway credential
//! the manifest takes, no anonymous platform, the default feed and a declared
//! channel, an undeclared channel, an unknown platform and the streamed
//! download.
//!
//! The profile is isolated per suite, as the bridge feed's suite isolates its
//! own, because the shared fixture has no `gateway:` section.

use std::sync::OnceLock;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, header};
use systemprompt_api::routes::gateway::gateway_router;
use systemprompt_test_fixtures::{
    TestBootstrap, init_services_bootstrap, seed_admin_credential, test_app_context_on,
    test_db_pool,
};
use tower::ServiceExt;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::common::body_to_string;

static SERVER: OnceLock<MockServer> = OnceLock::new();
static BOOT: OnceLock<TestBootstrap> = OnceLock::new();

const ASSET: &str = "systemprompt-harness-linux-x86_64.tar.gz";
const STABLE_DIGEST: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const CANARY_DIGEST: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
const RELEASES: &str = "/repos/systempromptio/harness/releases";

async fn server() -> &'static MockServer {
    if let Some(s) = SERVER.get() {
        return s;
    }
    let s = MockServer::start().await;
    SERVER.get_or_init(|| s)
}

fn gateway_yaml(api_base: &str) -> String {
    format!(
        r#"
credentials:
  anthropic:
    kind: platform
    secret: anthropic_api_key
providers:
  anthropic:
    credential: anthropic
    endpoints:
      api:
        wire: anthropic
        url: http://127.0.0.1:1
models:
  claude-fixture-1:
    clients:
    - claude
    pricing:
      input_per_million: 3.0
      output_per_million: 15.0
      cache_read_per_million: 0.0
deployments:
  claude-fixture-1:
  - anthropic/api
gateway:
  enabled: true
  harness_releases:
    repo: systempromptio/harness
    api_base: {api_base}
    assets:
      linux-x86_64: {ASSET}
    channels:
      canary:
        tag_prefix: harness-canary-v
"#
    )
}

async fn boot() -> &'static TestBootstrap {
    let base = server().await.uri();
    if let Some(b) = BOOT.get() {
        return b;
    }
    let b = init_services_bootstrap(&gateway_yaml(&base));
    BOOT.get_or_init(|| b)
}

async fn app() -> anyhow::Result<(Router, String)> {
    let b = boot().await;
    let pool = test_db_pool().await;
    let fixture = seed_admin_credential(&pool, "harness-release").await?;
    let ctx = test_app_context_on(&b).await;
    Ok((
        gateway_router(&ctx, ctx.admitted(), ctx.kernel()).expect("gateway router builds"),
        fixture.jwt.as_str().to_owned(),
    ))
}

fn get(uri: &str, token: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    builder.body(Body::empty()).expect("request must build")
}

fn release(base: &str, tag: &str, notes: &str) -> serde_json::Value {
    serde_json::json!({
        "tag_name": tag,
        "draft": false,
        "prerelease": false,
        "html_url": format!("https://example.invalid/{tag}"),
        "body": notes,
        "assets": [
            { "name": ASSET, "url": format!("{base}/asset/{tag}"), "size": 1234 },
            { "name": "SHA256SUMS", "url": format!("{base}/sums/{tag}"), "size": 64 }
        ]
    })
}

async fn mount_feed() -> &'static MockServer {
    let s = server().await;
    s.reset().await;
    let base = s.uri();
    Mock::given(method("GET"))
        .and(path(RELEASES))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            release(&base, "harness-v0.80.0", "## Stable\n- steady"),
            release(&base, "harness-canary-v0.80.3", "## Canary\n- bold"),
            release(&base, "bridge-v0.80.9", "not the harness"),
        ])))
        .mount(s)
        .await;
    for (tag, digest) in [
        ("harness-v0.80.0", STABLE_DIGEST),
        ("harness-canary-v0.80.3", CANARY_DIGEST),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/sums/{tag}")))
            .respond_with(
                ResponseTemplate::new(200).set_body_string(format!("{digest}  {ASSET}\n")),
            )
            .mount(s)
            .await;
    }
    s
}

#[tokio::test]
async fn an_anonymous_caller_is_refused_on_both_routes() -> anyhow::Result<()> {
    let (app, _token) = app().await?;

    for uri in [
        "/harness/latest?platform=linux-x86_64",
        "/harness/download/linux-x86_64",
    ] {
        let (status, body) = body_to_string(app.clone().oneshot(get(uri, None)).await?).await?;
        assert_eq!(status.as_u16(), 401, "{uri}: {body}");
    }
    Ok(())
}

#[tokio::test]
async fn the_default_feed_reports_the_newest_harness_release_with_its_notes() -> anyhow::Result<()>
{
    mount_feed().await;
    let (app, token) = app().await?;

    let (status, body) = body_to_string(
        app.oneshot(get("/harness/latest?platform=linux-x86_64", Some(&token)))
            .await?,
    )
    .await?;

    assert_eq!(status.as_u16(), 200, "{body}");
    let manifest: serde_json::Value = serde_json::from_str(&body)?;
    assert_eq!(manifest["version"], "0.80.0");
    assert_eq!(manifest["sha256"], STABLE_DIGEST);
    assert_eq!(manifest["size"], 1234);
    assert_eq!(manifest["notes"], "## Stable\n- steady");
    assert_eq!(
        manifest["notes_url"],
        "https://example.invalid/harness-v0.80.0"
    );
    Ok(())
}

#[tokio::test]
async fn a_declared_channel_reports_its_own_release() -> anyhow::Result<()> {
    mount_feed().await;
    let (app, token) = app().await?;

    let (status, body) = body_to_string(
        app.oneshot(get(
            "/harness/latest?platform=linux-x86_64&channel=canary&refresh=true",
            Some(&token),
        ))
        .await?,
    )
    .await?;

    assert_eq!(status.as_u16(), 200, "{body}");
    let manifest: serde_json::Value = serde_json::from_str(&body)?;
    assert_eq!(manifest["version"], "0.80.3");
    assert_eq!(manifest["sha256"], CANARY_DIGEST);
    Ok(())
}

#[tokio::test]
async fn an_undeclared_channel_and_an_unknown_platform_are_not_found() -> anyhow::Result<()> {
    mount_feed().await;
    let (app, token) = app().await?;

    let (status, body) = body_to_string(
        app.clone()
            .oneshot(get(
                "/harness/latest?platform=linux-x86_64&channel=beta",
                Some(&token),
            ))
            .await?,
    )
    .await?;
    assert_eq!(status.as_u16(), 404, "{body}");
    assert!(body.contains("release_channel_not_published"), "{body}");

    let (status, body) = body_to_string(
        app.oneshot(get("/harness/latest?platform=solaris-sparc", Some(&token)))
            .await?,
    )
    .await?;
    assert_eq!(status.as_u16(), 404, "{body}");
    assert!(body.contains("solaris-sparc"), "{body}");
    Ok(())
}

#[tokio::test]
async fn a_download_streams_the_channel_asset_under_its_published_filename() -> anyhow::Result<()> {
    let s = mount_feed().await;
    Mock::given(method("GET"))
        .and(path("/asset/harness-canary-v0.80.3"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"canary-bytes".to_vec()))
        .mount(s)
        .await;
    let (app, token) = app().await?;

    let response = app
        .oneshot(get(
            "/harness/download/linux-x86_64?channel=canary",
            Some(&token),
        ))
        .await?;
    let disposition = response
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let (status, body) = body_to_string(response).await?;

    assert_eq!(status.as_u16(), 200, "{body}");
    assert_eq!(body, "canary-bytes");
    assert_eq!(
        disposition.as_deref(),
        Some(format!("attachment; filename=\"{ASSET}\"").as_str())
    );
    Ok(())
}
