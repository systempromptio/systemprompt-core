//! The `gateway-http` routes as admitted gateway declarations, served
//! through the server's own gateway mount. A handler-verified declaration
//! reaches its handler, under a profile that enables the gateway so the
//! handler's own credential check answers, and a kernel-verified one sits
//! behind the gateway verifier; the routes of two declarations drawing the
//! shared gateway traffic scope share one budget per client; a remote role's
//! API key is refused on a converted route and on the public session mint, and
//! a key-purpose lookup that no holder of the gateway root prefix provides
//! refuses an API key with 503 on both.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use systemprompt_api::routes::gateway::gateway_operations;
use systemprompt_api::services::middleware::{
    JwtContextExtractor, ProtectionGuards, RoleGatewayGate,
};
use systemprompt_api::services::server::routes::{Composed, protected_gateway};
use systemprompt_extension::router::{DynGatewayKeyPurposes, GatewayKeyPurposes};
use systemprompt_manifest::profile::RateLimitsConfig;
use systemprompt_models::auth::{API_KEY_PREFIX, DynRequestAuthenticator};
use systemprompt_models::modules::ApiPaths;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::rate_budget::{assert_drew_spent_budget, drain};
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, fixture_admitted, init_services_bootstrap, test_app_context,
    test_app_context_on_with, test_database_url,
};
use systemprompt_traits::BoxedSource;
use tower::ServiceExt;

use super::served_gateway::{mount_layers, served_gateway, served_session_mint, with_peer};

#[derive(Debug)]
struct RolePurposes;

#[async_trait::async_trait]
impl GatewayKeyPurposes for RolePurposes {
    async fn purpose_of(&self, _presented: &str) -> Result<Option<String>, BoxedSource> {
        Ok(Some(format!("remote-session:{}", uuid::Uuid::new_v4())))
    }

    async fn account_of(
        &self,
        _presented: &str,
    ) -> Result<Option<systemprompt_identifiers::UserId>, BoxedSource> {
        Ok(None)
    }
}

async fn context() -> Arc<AppContext> {
    ensure_test_bootstrap();
    test_app_context(&test_database_url()).await
}

const GATEWAY_ENABLED: &str = r#"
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
"#;

async fn gateway_enabled_context() -> Arc<AppContext> {
    let boot = init_services_bootstrap(GATEWAY_ENABLED);
    test_app_context_on_with(&boot, fixture_admitted()).await
}

fn role_gate(ctx: &AppContext, key_purposes: Option<DynGatewayKeyPurposes>) -> ProtectionGuards {
    let authenticator = ctx
        .kernel()
        .state()
        .get::<DynRequestAuthenticator>()
        .expect("the test context composes a request authenticator")
        .clone();
    ProtectionGuards {
        gateway_role: Some(RoleGatewayGate {
            authenticator,
            key_purposes,
        }),
        ..ProtectionGuards::default()
    }
}

fn gateway_with(
    ctx: &AppContext,
    rate_limits: RateLimitsConfig,
    guards: ProtectionGuards,
) -> Router {
    let gateway = gateway_operations(ctx.kernel()).expect("the gateway member is admitted");
    let mut layers = mount_layers(ctx, rate_limits, guards);
    layers.bearer = Some(Arc::new(
        JwtContextExtractor::from_kernel(ctx.kernel().state())
            .expect("the test context composes a bearer extractor"),
    ));
    protected_gateway(
        Composed {
            admitted: ctx.admitted(),
            kernel: ctx.kernel(),
        },
        &layers,
        &gateway,
    )
    .expect("the gateway mount builds")
    .layer(axum::middleware::map_request(with_peer))
}

async fn call(
    app: Router,
    method: Method,
    path: &str,
    api_key: Option<&str>,
) -> (StatusCode, String) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(key) = api_key {
        request = request.header("x-api-key", key);
    }
    let response = app
        .oneshot(
            request
                .header("content-type", "application/json")
                .body(Body::from("{}"))
                .expect("request"),
        )
        .await
        .expect("the router answers");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

fn role_key() -> String {
    format!("{API_KEY_PREFIX}{}", uuid::Uuid::new_v4().simple())
}

#[tokio::test]
async fn a_handler_verified_declaration_reaches_its_handler() {
    let ctx = gateway_enabled_context().await;
    let app = served_gateway(&ctx).expect("the gateway mount builds");
    let (status, body) = call(app, Method::POST, "/messages/count_tokens", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
}

#[tokio::test]
async fn a_kernel_verified_declaration_sits_behind_the_gateway_verifier() {
    let ctx = context().await;
    for path in ["/me/provider-credentials", "/bridge/profile"] {
        let app = served_gateway(&ctx).expect("the gateway mount builds");
        let (status, body) = call(app, Method::GET, path, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}: {body}");
        assert!(body.contains("missing_credential"), "{path}: {body}");
    }
}

const BURST_SECONDS: u64 = 10;

async fn assert_draws_the_gateway_budget_models_spent(method: Method, path: &str) {
    let ctx = context().await;
    let mut limits = RateLimitsConfig::testing();
    limits.gateway_per_second = 1;
    limits.burst_multiplier = BURST_SECONDS;
    let burst = limits.gateway_per_second * BURST_SECONDS;
    let app = gateway_with(
        &ctx,
        limits,
        ProtectionGuards::from_context(&ctx).expect("guards"),
    );
    let app = &app;
    let (first, _) = call(app.clone(), Method::GET, "/models", None).await;
    assert_ne!(first, StatusCode::TOO_MANY_REQUESTS);
    let spent = drain(400, |_| async move {
        let (status, _) = call(app.clone(), Method::GET, "/models", None).await;
        anyhow::Ok(status == StatusCode::TOO_MANY_REQUESTS)
    })
    .await
    .expect("the models route answers");
    let since = spent
        .refused_at
        .expect("the models route spends the gateway traffic budget");
    let method = &method;
    let drained = drain(burst, |_| async move {
        let (status, _) = call(app.clone(), method.clone(), path, None).await;
        anyhow::Ok(status == StatusCode::TOO_MANY_REQUESTS)
    })
    .await
    .expect("the second route answers");
    assert_drew_spent_budget(&drained, burst, 1, since, &format!("{method} {path}"))
        .expect("the second route is refused");
}

#[tokio::test]
async fn two_declarations_drawing_the_gateway_traffic_scope_share_one_budget() {
    assert_draws_the_gateway_budget_models_spent(Method::POST, "/messages/count_tokens").await;
}

#[tokio::test]
async fn a_gateway_http_route_and_a_drive_route_share_the_gateway_traffic_budget() {
    assert_draws_the_gateway_budget_models_spent(
        Method::GET,
        ApiPaths::gateway_relative(ApiPaths::BRIDGE_DRIVE_MANIFEST),
    )
    .await;
}

#[tokio::test]
async fn a_role_key_is_refused_on_a_converted_route() {
    let ctx = context().await;
    let app = gateway_with(
        &ctx,
        RateLimitsConfig::disabled(),
        role_gate(&ctx, Some(Arc::new(RolePurposes))),
    );
    let (status, body) = call(app, Method::POST, "/bridge/heartbeat", Some(&role_key())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
}

#[tokio::test]
async fn a_key_purpose_lookup_no_holder_provides_refuses_an_api_key_on_a_converted_route() {
    let ctx = context().await;
    let app = gateway_with(&ctx, RateLimitsConfig::disabled(), role_gate(&ctx, None));
    let (status, body) = call(app, Method::POST, "/bridge/heartbeat", Some(&role_key())).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
}

#[tokio::test]
async fn a_role_key_is_refused_on_the_session_mint() {
    let ctx = context().await;
    let app = served_session_mint(&ctx, role_gate(&ctx, Some(Arc::new(RolePurposes))));
    let path = format!("{}/sessions", ApiPaths::GATEWAY_PUBLIC_BASE);
    let (status, body) = call(app, Method::POST, &path, Some(&role_key())).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
}

#[tokio::test]
async fn a_key_purpose_lookup_no_holder_provides_refuses_an_api_key_on_the_session_mint() {
    let ctx = context().await;
    let app = served_session_mint(&ctx, role_gate(&ctx, None));
    let path = format!("{}/sessions", ApiPaths::GATEWAY_PUBLIC_BASE);
    let (status, body) = call(app, Method::POST, &path, Some(&role_key())).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
}
