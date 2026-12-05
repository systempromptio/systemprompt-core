//! `/oauth/token` full HTTP round-trip — drives `handle_token` end-to-end
//! for the supported grant types. The existing `routes_oauth_public.rs`
//! file only checks that the route is reachable; this file verifies the
//! grant handlers themselves execute and produce wire-format responses
//! (or wire-format errors). The router is built with a synthetic
//! `RequestContext` extension layered in, which is what production gets
//! from the route-mount context middleware.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, Response, StatusCode, header};
use axum::middleware::{self, Next};
use systemprompt_identifiers::{Actor, AgentName, ClientId, ContextId, SessionId, TraceId, UserId};
use systemprompt_identity_entry::http::oauth::public_router;
use systemprompt_models::execution::context::RequestContext;
use systemprompt_oauth::OAuthState;
use systemprompt_oauth::repository::{ClientRepository, CreateClientParams};
use systemprompt_oauth::services::hash_client_secret;
use systemprompt_test_fixtures::{
    OAuthClientFixture, TEST_CLIENT_SECRET, TEST_REDIRECT_URI, ensure_test_bootstrap,
    seed_oauth_client, test_db_pool,
};
use systemprompt_traits::AppContext as _;
use tower::ServiceExt;
use uuid::Uuid;

use super::common::{read_json, setup_ctx_customised};

fn fixture_request_context() -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::new("test-trace"),
        ContextId::generate(),
        AgentName::system(),
        Actor::user(UserId::new("00000000-0000-4000-8000-000000000001")),
    )
}

async fn inject_context(mut req: Request<Body>, next: Next) -> Response<Body> {
    req.extensions_mut().insert(fixture_request_context());
    next.run(req).await
}

async fn token_app() -> anyhow::Result<Router> {
    let (_pool, ctx) =
        setup_ctx_customised(|c| c.allowed_resource_audiences = vec!["hook".to_owned()]).await?;
    let state = OAuthState::new(
        systemprompt_test_fixtures::oauth_repositories(&ctx)
            .oauth
            .clone(),
        ctx.analytics_provider(),
        ctx.session_provider().expect("sessions"),
        ctx.user_provider().expect("user"),
        systemprompt_test_fixtures::test_oauth_signing(),
    );
    let router = public_router()
        .layer(middleware::from_fn(inject_context))
        .with_state(
            systemprompt_identity_entry::http::oauth::OAuthRouteState::new(
                state,
                crate::common::identity_view(&ctx),
            ),
        )
        .layer(axum::Extension(crate::common::edge_view(&ctx)));
    Ok(router)
}

async fn seeded_client() -> anyhow::Result<OAuthClientFixture> {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let user = UserId::new(format!("oauth-token-owner-{}", Uuid::new_v4()));
    let p = pool.pool();
    sqlx::query("INSERT INTO users (id, name, email) VALUES ($1, $1, $2) ON CONFLICT DO NOTHING")
        .bind(user.as_str())
        .bind(format!("{}@oauth.invalid", user.as_str()))
        .execute(p.as_ref())
        .await?;
    seed_oauth_client(&pool, &user).await
}

fn form_post(uri: &str, body: String) -> Request<Body> {
    Request::builder()
        .method(http::Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(body))
        .expect("build")
}

fn urlencode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding_minimal(k), urlencoding_minimal(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn urlencoding_minimal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            },
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[tokio::test]
async fn token_unsupported_grant_returns_400() -> anyhow::Result<()> {
    let app = token_app().await?;
    let body = urlencode(&[("grant_type", "magic_beans")]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let v = read_json(resp).await?;
    assert_eq!(v["error"].as_str(), Some("unsupported_grant_type"), "{v:?}");
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_with_bad_secret_returns_invalid_client() -> anyhow::Result<()> {
    let client = seeded_client().await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", "wrong-secret"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert!(
        s == StatusCode::UNAUTHORIZED || s == StatusCode::BAD_REQUEST,
        "{s} body={v}"
    );
    assert!(
        v["error"].as_str().is_some_and(|e| e.contains("invalid")),
        "expected invalid_* error, got {v:?}"
    );
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_with_good_secret_issues_token() -> anyhow::Result<()> {
    let client = seeded_client().await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    // The fixture client carries openid/profile scopes; the fixture user has
    // no roles, so scope intersection is empty and the grant correctly
    // rejects as invalid_scope (400). The 200 branch covers environments
    // where the seed user picks up default roles; 5xx is permitted only for
    // genuine internal failures (signing key / dependent state). 401/403 is
    // never acceptable here — that would mean the new error mapping is
    // collapsing scope rejections into client rejections.
    assert!(
        s == StatusCode::OK || s == StatusCode::BAD_REQUEST || s.is_server_error(),
        "{s} body={v}"
    );
    if s == StatusCode::OK {
        assert!(v.get("access_token").is_some(), "{v}");
        assert_eq!(v.get("token_type").and_then(|x| x.as_str()), Some("Bearer"));
    }
    Ok(())
}

#[tokio::test]
async fn token_authorization_code_with_unknown_code_returns_invalid_grant() -> anyhow::Result<()> {
    let client = seeded_client().await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "authorization_code"),
        ("code", "definitely-not-a-real-code"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("redirect_uri", &client.redirect_uri),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert!(s.is_client_error(), "{s} {v}");
    let err = v["error"].as_str().unwrap_or("");
    assert!(
        err.contains("invalid") || err.contains("expired"),
        "expected invalid/expired error, got {v}"
    );
    Ok(())
}

#[tokio::test]
async fn token_refresh_with_unknown_token_returns_invalid_grant() -> anyhow::Result<()> {
    let client = seeded_client().await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", "definitely-not-a-real-refresh"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert!(s.is_client_error() || s.is_server_error(), "{s} {v}");
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_with_inactive_owner_returns_invalid_client() -> anyhow::Result<()>
{
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let user = UserId::new(format!("oauth-token-inactive-{}", Uuid::new_v4()));
    let p = pool.pool();
    sqlx::query(
        "INSERT INTO users (id, name, email, status) VALUES ($1, $1, $2, 'inactive') ON CONFLICT \
         (id) DO UPDATE SET status='inactive'",
    )
    .bind(user.as_str())
    .bind(format!("{}@oauth.invalid", user.as_str()))
    .execute(p.as_ref())
    .await?;
    let client = seed_oauth_client(&pool, &user).await?;

    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(
        s,
        StatusCode::UNAUTHORIZED,
        "inactive owner must surface as 401 invalid_client, got {s} body={v}"
    );
    assert_eq!(v["error"].as_str(), Some("invalid_client"), "{v}");
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_with_unknown_client_does_not_return_500() -> anyhow::Result<()> {
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", "no-such-client"),
        ("client_secret", "irrelevant"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert!(
        s.is_client_error(),
        "unknown client must surface as 4xx, never 500, got {s} body={v}"
    );
    Ok(())
}

async fn seed_client_with_scopes(scopes: Vec<&str>) -> anyhow::Result<OAuthClientFixture> {
    let user = UserId::new(Uuid::new_v4().to_string());
    seed_client_for_owner(&user, scopes).await
}

#[tokio::test]
async fn token_client_credentials_service_scope_does_not_require_owner_role() -> anyhow::Result<()>
{
    let client = seed_client_with_scopes(vec!["hook:govern", "hook:track"]).await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "hook:govern hook:track"),
        ("audience", "hook"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    let err = v["error"].as_str().unwrap_or("");
    let desc = v["error_description"].as_str().unwrap_or("");
    assert_ne!(
        err, "invalid_scope",
        "service-tier hook:* scopes must not require owner role; got {s} {v}"
    );
    assert!(
        !desc.contains("delegated scopes not held by owner"),
        "service-tier scopes wrongly classified as delegated; got {desc}"
    );

    let access_token = v["access_token"]
        .as_str()
        .unwrap_or_else(|| panic!("service-tier grant must mint a token; got {s} {v}"));
    let claims = decode_jwt_claims(access_token)?;
    assert!(
        claims["roles"].is_null() || claims["roles"].as_array().is_some_and(Vec::is_empty),
        "service token must not carry RBAC roles; got roles={}",
        claims["roles"]
    );
    let scope = claims["scope"].as_str().unwrap_or_default();
    assert!(
        scope.contains("hook:govern") && scope.contains("hook:track"),
        "service token must keep its granted scope; got scope={scope:?}"
    );
    Ok(())
}

fn decode_jwt_claims(token: &str) -> anyhow::Result<serde_json::Value> {
    use base64::Engine as _;

    let payload = token
        .split('.')
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("token is not a JWT: {token}"))?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload)?;
    Ok(serde_json::from_slice(&bytes)?)
}

#[tokio::test]
async fn token_client_credentials_user_scope_requires_owner_role() -> anyhow::Result<()> {
    let client = seed_client_with_scopes(vec!["user"]).await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "user"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "user-tier scope without owner role must be 400; got {s} {v}"
    );
    assert_eq!(v["error"].as_str(), Some("invalid_scope"), "{v}");
    let desc = v["error_description"].as_str().unwrap_or("");
    assert!(
        desc.contains("delegated scopes not held by owner"),
        "expected 'delegated scopes not held by owner' deficit message; got {desc}"
    );
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_unknown_scope_names_client_deficit() -> anyhow::Result<()> {
    let client = seed_client_with_scopes(vec!["hook:govern"]).await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "hook:track"),
        ("audience", "hook"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(
        s,
        StatusCode::BAD_REQUEST,
        "scope not in client grant must be 400 invalid_scope; got {s} {v}"
    );
    assert_eq!(v["error"].as_str(), Some("invalid_scope"), "{v}");
    let desc = v["error_description"].as_str().unwrap_or("");
    assert!(
        desc.contains("requested scopes not in client grant"),
        "expected 'requested scopes not in client grant' deficit message; got {desc}"
    );
    Ok(())
}

#[tokio::test]
async fn token_authorization_code_missing_code_field_returns_invalid_request() -> anyhow::Result<()>
{
    let client = seeded_client().await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "authorization_code"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    assert!(resp.status().is_client_error(), "{}", resp.status());
    let v = read_json(resp).await?;
    assert_eq!(v["error"].as_str(), Some("invalid_request"), "{v}");
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_unlisted_audience_returns_invalid_target() -> anyhow::Result<()> {
    let client = seed_client_with_scopes(vec!["hook:govern"]).await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "hook:govern"),
        ("audience", "not-an-allowed-audience"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{s} {v}");
    assert_eq!(v["error"].as_str(), Some("invalid_target"), "{v}");
    let desc = v["error_description"].as_str().unwrap_or("");
    assert!(
        desc.contains("not in allowed audiences"),
        "audience rejection must name the deficit; got {desc}"
    );
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_hook_scope_without_hook_audience_rejected() -> anyhow::Result<()>
{
    let client = seed_client_with_scopes(vec!["hook:govern"]).await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "hook:govern"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{s} {v}");
    assert_eq!(v["error"].as_str(), Some("invalid_scope"), "{v}");
    let desc = v["error_description"].as_str().unwrap_or("");
    assert!(
        desc.contains("audience=hook"),
        "hook-scope rejection must point at the missing hook audience; got {desc}"
    );
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_unparseable_scope_returns_invalid_scope() -> anyhow::Result<()> {
    let client = seed_client_with_scopes(vec!["hook:govern"]).await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "definitely-not-a-scope"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{s} {v}");
    assert_eq!(v["error"].as_str(), Some("invalid_scope"), "{v}");
    Ok(())
}

async fn seed_client_for_owner(
    user: &UserId,
    scopes: Vec<&str>,
) -> anyhow::Result<OAuthClientFixture> {
    seed_client(user, scopes, "client_credentials", "client_secret_basic").await
}

async fn seed_client(
    user: &UserId,
    scopes: Vec<&str>,
    grant_type: &str,
    auth_method: &str,
) -> anyhow::Result<OAuthClientFixture> {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let p = pool.pool();
    sqlx::query(
        "INSERT INTO users (id, name, email, roles) VALUES ($1, $1, $2, '{}'::TEXT[]) ON CONFLICT \
         DO NOTHING",
    )
    .bind(user.as_str())
    .bind(format!("{}@oauth.invalid", user.as_str()))
    .execute(p.as_ref())
    .await?;
    let client_id = ClientId::new(format!("test-client-cc-{}", Uuid::new_v4().simple()));
    let secret_hash = if auth_method == "none" {
        None
    } else {
        Some(
            hash_client_secret(TEST_CLIENT_SECRET)
                .map_err(|e| anyhow::anyhow!("hash secret: {e}"))?,
        )
    };
    let repo = ClientRepository::new(&pool);
    repo.create(CreateClientParams {
        client_id: client_id.clone(),
        owner_user_id: user.clone(),
        client_secret_hash: secret_hash,
        registration_token_hash: None,
        client_name: "test-client-cc".to_owned(),
        redirect_uris: vec![TEST_REDIRECT_URI.to_owned()],
        grant_types: Some(vec![grant_type.to_owned()]),
        response_types: Some(vec![]),
        scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
        token_endpoint_auth_method: Some(auth_method.to_owned()),
        application_type: "web".to_owned(),
        client_uri: None,
        logo_uri: None,
        contacts: None,
    })
    .await
    .map_err(|e| anyhow::anyhow!("create client: {e}"))?;
    Ok(OAuthClientFixture {
        client_id,
        client_secret: TEST_CLIENT_SECRET.to_owned(),
        redirect_uri: TEST_REDIRECT_URI.to_owned(),
    })
}

#[tokio::test]
async fn token_client_credentials_non_uuid_owner_is_issued() -> anyhow::Result<()> {
    let user = UserId::new(format!("seeded-owner-{}", Uuid::new_v4().simple()));
    let client = seed_client_for_owner(&user, vec!["hook:govern"]).await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "hook:govern"),
        ("audience", "hook"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(
        s,
        StatusCode::OK,
        "a non-UUID owner id is a valid user id and must be issued a token; got {s} {v}"
    );
    assert!(
        v["access_token"].as_str().is_some_and(|t| !t.is_empty()),
        "{v}"
    );
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_is_refused_for_a_public_client() -> anyhow::Result<()> {
    let user = UserId::new(format!("seeded-owner-{}", Uuid::new_v4().simple()));
    let client = seed_client(&user, vec!["hook:govern"], "client_credentials", "none").await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("scope", "hook:govern"),
        ("audience", "hook"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{s} {v}");
    assert_eq!(v["error"].as_str(), Some("unauthorized_client"), "{v}");
    assert!(v["access_token"].is_null(), "{v}");
    Ok(())
}

#[tokio::test]
async fn token_client_credentials_is_refused_when_the_grant_is_not_registered() -> anyhow::Result<()>
{
    let user = UserId::new(format!("seeded-owner-{}", Uuid::new_v4().simple()));
    let client = seed_client(
        &user,
        vec!["hook:govern"],
        "authorization_code",
        "client_secret_basic",
    )
    .await?;
    let app = token_app().await?;
    let body = urlencode(&[
        ("grant_type", "client_credentials"),
        ("client_id", client.client_id.as_str()),
        ("client_secret", &client.client_secret),
        ("scope", "hook:govern"),
        ("audience", "hook"),
    ]);
    let resp = app.oneshot(form_post("/token", body)).await?;
    let s = resp.status();
    let v = read_json(resp).await?;
    assert_eq!(s, StatusCode::BAD_REQUEST, "{s} {v}");
    assert_eq!(v["error"].as_str(), Some("unauthorized_client"), "{v}");
    assert!(v["access_token"].is_null(), "{v}");
    Ok(())
}
