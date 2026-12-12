//! Restricted roles and anonymous gateway access on the server's own router
//! and database: an account reaches its listed route and no other with each
//! credential the instance issues, a role added after a token was minted
//! confines that token, an administrator and an ordinary account are
//! unaffected, the public pages still open, and an anonymous web session is
//! refused by the gateway unless the profile admits it.

use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use systemprompt_api::services::middleware::RESTRICTED_ROLE_KEY;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{JwtToken, UserId};
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::{
    RestrictedRoleConfig, RestrictedRoles, RestrictedRouteConfig,
};
use systemprompt_models::auth::DynRequestAuthenticator;
use systemprompt_models::modules::ApiPaths;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, init_services_bootstrap, seed_anonymous_credential,
    seed_bridge_credential, seed_drive_credential, test_app_context_on, test_db_pool,
    user_repository,
};
use systemprompt_users::{
    ApiKeyKind, ApiKeyLifetime, ApiKeyLimits, ApiKeyService, IssueApiKeyParams,
};
use tower::ServiceExt;

use super::common::{edge_view, setup_ctx, setup_ctx_customised};
use super::gateway_enabled_routes::GATEWAY_YAML;
use super::served_gateway::served_gateway;

const PAGE: &str = "restricted-roles-public-page";

fn restrict(config: &mut Config) {
    config.restricted_roles = RestrictedRoles::compile(&[RestrictedRoleConfig {
        role: "demo".to_owned(),
        routes: vec![RestrictedRouteConfig {
            methods: vec!["GET".to_owned()],
            path: ApiPaths::HEALTH.to_owned(),
        }],
    }])
    .expect("the list compiles");
}

fn full_router(ctx: &Arc<AppContext>) -> Result<Router> {
    systemprompt_api::services::server::setup_api_server(
        ctx,
        systemprompt_api::services::server::routes::Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        None,
        &Arc::new(systemprompt_api::services::server::ReadinessState::new()),
    )
}

async fn restricted_server() -> Result<(DbPool, Arc<AppContext>, Router)> {
    let (db, ctx) = setup_ctx_customised(restrict).await?;
    let router = full_router(&ctx)?;
    Ok((db, ctx, router))
}

async fn set_roles(ctx: &AppContext, user: &UserId, roles: &[&str]) -> Result<()> {
    let roles: Vec<String> = roles.iter().map(|role| (*role).to_owned()).collect();
    user_repository(ctx).assign_roles(user, &roles).await?;
    Ok(())
}

async fn confined(
    router: &Router,
    method: Method,
    uri: &str,
    headers: &[(&str, String)],
) -> Result<bool> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1");
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    let mut request = request.body(Body::empty())?;
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4100))));
    let response = router.clone().oneshot(request).await?;
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024).await?;
    let refused = String::from_utf8_lossy(&body).contains(RESTRICTED_ROLE_KEY);
    assert_eq!(
        refused,
        refused && status == StatusCode::FORBIDDEN,
        "the gate refuses with 403: {status}"
    );
    Ok(refused)
}

fn bearer(token: &JwtToken) -> (&'static str, String) {
    ("authorization", format!("Bearer {}", token.as_str()))
}

const UNLISTED: [(Method, &str); 8] = [
    (Method::POST, ApiPaths::HEALTH),
    (Method::GET, ApiPaths::HEALTH_DETAIL),
    (Method::POST, ApiPaths::GATEWAY_MESSAGES),
    (Method::GET, ApiPaths::GATEWAY_MODELS),
    (Method::GET, ApiPaths::BRIDGE_WHOAMI),
    (Method::GET, ApiPaths::DOCUMENTS),
    (Method::POST, "/api/v1/mcp/docs/mcp"),
    (Method::POST, "/api/v1/agents/docs"),
];

#[tokio::test]
async fn a_role_added_after_the_token_was_minted_confines_it() -> Result<()> {
    let (db, ctx, router) = restricted_server().await?;
    let demo = seed_bridge_credential(&db, "restricted-demo@fixture.invalid").await?;
    set_roles(&ctx, &demo.user_id, &["user", "demo"]).await?;
    let carried = [bearer(&demo.jwt)];
    assert!(!confined(&router, Method::GET, ApiPaths::HEALTH, &carried).await?);
    for (method, path) in UNLISTED {
        assert!(
            confined(&router, method.clone(), path, &carried).await?,
            "{method} {path}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn each_issued_credential_is_confined() -> Result<()> {
    let (db, ctx, router) = restricted_server().await?;
    let demo = seed_bridge_credential(&db, "restricted-carriers@fixture.invalid").await?;
    set_roles(&ctx, &demo.user_id, &["user", "demo"]).await?;
    let drive = seed_drive_credential(&db, "restricted-drive@fixture.invalid").await?;
    set_roles(&ctx, &drive.user_id, &["user", "demo"]).await?;
    let key = ApiKeyService::new(user_repository(&ctx), ApiKeyLifetime::unbounded())
        .issue(IssueApiKeyParams {
            user_id: &demo.user_id,
            name: "restricted",
            expires_at: None,
            limits: &ApiKeyLimits::default(),
            scopes: &[],
            purpose: None,
            kind: ApiKeyKind::User,
        })
        .await?
        .secret;
    let other = seed_bridge_credential(&db, "restricted-other@fixture.invalid").await?;
    let cookie = ("cookie", format!("access_token={}", demo.jwt.as_str()));
    for carried in [
        vec![cookie.clone()],
        vec![("x-systemprompt-authorization", demo.jwt.as_str().to_owned())],
        vec![("x-api-key", key.clone())],
        vec![("authorization", format!("Bearer {key}"))],
        vec![bearer(&drive.jwt)],
        vec![bearer(&other.jwt), cookie],
    ] {
        assert!(
            confined(&router, Method::GET, ApiPaths::GATEWAY_MODELS, &carried).await?,
            "{:?}",
            carried.iter().map(|(name, _)| name).collect::<Vec<_>>()
        );
    }
    assert!(
        !confined(
            &router,
            Method::GET,
            ApiPaths::GATEWAY_MODELS,
            &[bearer(&other.jwt)]
        )
        .await?
    );
    Ok(())
}

#[tokio::test]
async fn an_administrator_and_an_ordinary_account_are_unaffected() -> Result<()> {
    let (db, ctx, router) = restricted_server().await?;
    let admin = seed_bridge_credential(&db, "restricted-admin@fixture.invalid").await?;
    set_roles(&ctx, &admin.user_id, &["admin", "user", "demo"]).await?;
    let ordinary = seed_bridge_credential(&db, "restricted-none@fixture.invalid").await?;
    for (method, path) in UNLISTED {
        for credential in [&admin, &ordinary] {
            assert!(
                !confined(&router, method.clone(), path, &[bearer(&credential.jwt)]).await?,
                "{method} {path}"
            );
        }
        assert!(!confined(&router, method.clone(), path, &[]).await?);
    }
    Ok(())
}

#[tokio::test]
async fn the_default_profile_confines_no_one() -> Result<()> {
    let (db, ctx) = setup_ctx().await?;
    let router = full_router(&ctx)?;
    let demo = seed_bridge_credential(&db, "unrestricted-demo@fixture.invalid").await?;
    set_roles(&ctx, &demo.user_id, &["user", "demo"]).await?;
    for (method, path) in UNLISTED {
        assert!(!confined(&router, method.clone(), path, &[bearer(&demo.jwt)]).await?);
    }
    Ok(())
}

#[tokio::test]
async fn a_public_page_opens_for_a_confined_account() -> Result<()> {
    let (db, ctx) = setup_ctx_customised(restrict).await?;
    let page = ctx.app_paths().web().dist().join(PAGE);
    std::fs::create_dir_all(&page)?;
    std::fs::write(page.join("index.html"), "<h1>public</h1>")?;
    let router = full_router(&ctx)?;
    let demo = seed_bridge_credential(&db, "restricted-page@fixture.invalid").await?;
    set_roles(&ctx, &demo.user_id, &["user", "demo"]).await?;
    let carried = [("cookie", format!("access_token={}", demo.jwt.as_str()))];
    assert!(!confined(&router, Method::GET, &format!("/{PAGE}"), &carried).await?);
    assert!(confined(&router, Method::GET, "/api/v1/nothing-here", &carried).await?);
    Ok(())
}

async fn gateway_call(
    app: Router,
    method: Method,
    uri: &str,
    token: Option<&JwtToken>,
) -> Result<(StatusCode, String)> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        let (name, value) = bearer(token);
        request = request.header(name, value);
    }
    let response = app
        .oneshot(request.body(Body::from(
            r#"{"model":"claude-fixture-1","max_tokens":1,"messages":[{"role":"user","content":"x"}]}"#,
        ))?)
        .await?;
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024).await?;
    Ok((status, String::from_utf8_lossy(&body).into_owned()))
}

#[tokio::test]
async fn an_anonymous_session_is_refused_inference() -> Result<()> {
    let boot = init_services_bootstrap(GATEWAY_YAML);
    let ctx = test_app_context_on(&boot).await;
    let pool = test_db_pool().await;
    let app = served_gateway(&ctx)?.layer(axum::Extension(edge_view(&ctx)));
    let anonymous = seed_anonymous_credential(&pool, "gateway-anon@fixture.invalid").await?;
    let person = seed_bridge_credential(&pool, "gateway-person@fixture.invalid").await?;
    for path in ["/messages", "/messages/count_tokens", "/fetch"] {
        let (status, body) =
            gateway_call(app.clone(), Method::POST, path, Some(&anonymous.jwt)).await?;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}: {body}");
        let (status, body) =
            gateway_call(app.clone(), Method::POST, path, Some(&person.jwt)).await?;
        assert_ne!(status, StatusCode::UNAUTHORIZED, "{path}: {body}");
    }
    Ok(())
}

#[tokio::test]
async fn the_gateway_decode_admits_an_anonymous_session_only_when_configured() -> Result<()> {
    let (db, refusing) = setup_ctx().await?;
    let (_db, admitting) =
        setup_ctx_customised(|config| config.anonymous_access.gateway = true).await?;
    let anonymous = seed_anonymous_credential(&db, "decode-anon@fixture.invalid").await?;
    let authenticator = |ctx: &AppContext| {
        ctx.kernel()
            .state()
            .get::<DynRequestAuthenticator>()
            .cloned()
    };
    assert!(
        authenticator(&refusing)?
            .decode_for_gateway(&anonymous.jwt)
            .await
            .is_err()
    );
    assert!(
        authenticator(&admitting)?
            .decode_for_gateway(&anonymous.jwt)
            .await
            .is_ok()
    );
    Ok(())
}

#[tokio::test]
async fn the_model_catalogue_is_open_until_the_profile_closes_it() -> Result<()> {
    let (db, open) = setup_ctx().await?;
    let (_db, closed) =
        setup_ctx_customised(|config| config.anonymous_access.model_catalog = false).await?;
    let anonymous = seed_anonymous_credential(&db, "catalog-anon@fixture.invalid").await?;
    let person = seed_bridge_credential(&db, "catalog-person@fixture.invalid").await?;
    for path in ["/models", "/"] {
        let served = served_gateway(&open)?;
        let (status, _) = gateway_call(served, Method::GET, path, None).await?;
        assert_ne!(status, StatusCode::UNAUTHORIZED, "open {path}");
        let app = served_gateway(&closed)?;
        for token in [None, Some(&anonymous.jwt)] {
            let (status, _) = gateway_call(app.clone(), Method::GET, path, token).await?;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "closed {path}");
        }
        let (status, _) = gateway_call(app, Method::GET, path, Some(&person.jwt)).await?;
        assert_ne!(status, StatusCode::UNAUTHORIZED, "closed {path}, signed in");
    }
    Ok(())
}
