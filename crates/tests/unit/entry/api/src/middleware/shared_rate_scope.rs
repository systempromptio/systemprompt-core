//! A shared rate scope is one per-client throttle however many mounts name
//! it: a route protected by one mount and a route protected by another, both
//! drawing on the documents scope, exhaust one budget together, while two
//! mounts naming only the same scope text keep a budget each. The limiter is
//! built over the fixture database, and each request carries the anonymous
//! context the session middleware stamps before a public mount.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, Request};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use systemprompt_api::services::middleware::{
    A2AContextMiddleware, BodyBudget, ContextExtractor, McpContextMiddleware, MountLayers,
    ProtectionGuards, PublicContextMiddleware, RateLimitState, UserOnlyContextMiddleware, protect,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, RateBudget, RateLimit, RouteProtection, SharedRateScope,
};
use systemprompt_identifiers::{Actor, AgentName, ContextId, SessionId, TraceId, UserId};
use systemprompt_manifest::profile::{
    DEFAULT_MAX_ROUTE_BODY_BYTES, RateLimitsConfig, UiSessionConfig,
};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::UserType;
use systemprompt_models::execution::ContextExtractionError;
use systemprompt_test_fixtures::rate_budget::{Drained, assert_drew_spent_budget, drain};
use systemprompt_test_fixtures::{fixture_config, test_db_pool};
use systemprompt_users::UserRateLimitBucketRepository;
use tower::ServiceExt;

const BASE: &str = "/api/v1/documents";
const BURST: u64 = 10;

#[derive(Clone)]
struct NoContext;

#[async_trait::async_trait]
impl ContextExtractor for NoContext {
    async fn extract_from_headers(
        &self,
        _headers: &HeaderMap,
    ) -> Result<RequestContext, ContextExtractionError> {
        Err(ContextExtractionError::MissingAuthHeader)
    }
}

async fn layers() -> MountLayers {
    let mut config = fixture_config("postgres://localhost/shared-rate-scope");
    config.rate_limits = RateLimitsConfig {
        disabled: false,
        burst_multiplier: BURST,
        content_per_second: 1,
        ..RateLimitsConfig::default()
    };
    config.trusted_proxies = Vec::new();
    let db = test_db_pool().await;
    MountLayers {
        reservations: systemprompt_test_fixtures::reservations(),
        limits: RateLimitState::new(&config, Arc::new(UserRateLimitBucketRepository::new(&db))),
        public: PublicContextMiddleware::new(),
        user: UserOnlyContextMiddleware::new(NoContext),
        user_ui: UserOnlyContextMiddleware::new(NoContext),
        a2a: A2AContextMiddleware::new(NoContext, 1024, BodyBudget::new(64 * 1024 * 1024)),
        mcp: McpContextMiddleware::new(NoContext),
        bearer: None,
        guards: ProtectionGuards::default(),
        body_ceiling: DEFAULT_MAX_ROUTE_BODY_BYTES,
        ui_session: UiSessionConfig::default(),
    }
}

fn mounted(layers: &MountLayers, rate: RateLimit) -> Router {
    let protection =
        RouteProtection::new(AuthzPolicy::public(), ContextKind::Public).with_rate_limit(rate);
    protect(
        Router::new().route("/", get(|| async { "ok" })),
        &protection,
        layers,
        BASE,
    )
    .expect("a public protection with a rate limit mounts")
}

fn anonymous() -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("shared-rate-scope").expect("valid AgentName"),
        Actor::user(UserId::new("shared-rate-scope-visitor")),
    )
    .with_user_type(UserType::Anon)
}

async fn status(router: Router) -> StatusCode {
    let mut request = Request::builder()
        .uri("/")
        .body(Body::empty())
        .expect("request");
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4343))));
    request.extensions_mut().insert(anonymous());
    router.oneshot(request).await.expect("infallible").status()
}

async fn drain_mount(router: &Router, limit: u64) -> Drained {
    drain(limit, |_| async move {
        anyhow::Ok(status(router.clone()).await == StatusCode::TOO_MANY_REQUESTS)
    })
    .await
    .expect("the mount answers")
}

#[tokio::test]
async fn two_mounts_drawing_on_one_shared_scope_share_one_budget() {
    let layers = layers().await;
    let shared = RateLimit::shared(SharedRateScope::Documents);
    let first = mounted(&layers, shared);
    let second = mounted(&layers, shared);
    assert_eq!(status(first.clone()).await, StatusCode::OK);
    let since = drain_mount(&first, 400)
        .await
        .refused_at
        .expect("the first mount spends the documents budget");
    let drained = drain_mount(&second, BURST).await;
    assert_drew_spent_budget(&drained, BURST, 1, since, "the second mount")
        .expect("the second mount is refused");
}

#[tokio::test]
async fn two_mounts_naming_only_the_same_scope_text_keep_a_budget_each() {
    let layers = layers().await;
    let own = RateLimit::new("documents", RateBudget::Content);
    let first = mounted(&layers, own);
    let second = mounted(&layers, own);
    assert_eq!(status(first.clone()).await, StatusCode::OK);
    assert_eq!(
        drain_mount(&second, BURST).await.admitted,
        BURST,
        "negative control: each mount builds its own throttle"
    );
    assert!(
        drain_mount(&first, 400).await.refused_at.is_some(),
        "the first mount's own budget is spent"
    );
}
