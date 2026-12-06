//! The scheduler's `POST /api/v1/admin/services/refresh`, through its route
//! set.
//!
//! The fixture profile declares no bundle sources, so a refresh resolves to
//! the baked tree. That is the shape every deployment without a services
//! source sees, and it is what the unchanged/no-restart arms assert.

use std::sync::Arc;
use std::time::Duration;
use systemprompt_test_fixtures::AppContextSeeds as _;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use systemprompt_extension::StandingTag;
use systemprompt_extension::reserved::SERVICES_REFRESH_ROW;
use systemprompt_extension::router::capability_response;
use systemprompt_identifiers::{
    Actor, AgentName, ContextId, ExtensionId, SessionId, TraceId, UserId,
};
use systemprompt_loader::BootContext;
use systemprompt_manifest::services::root::{ActiveServicesRoot, ServicesProvenance};
use systemprompt_models::RequestContext;
use systemprompt_runtime::services_refresh::{
    RefreshLock, ServicesRefreshAuthority, ServicesRefreshError,
};
use systemprompt_runtime::{AppContext, AppContextBuilder};
use systemprompt_scheduler::http::services_routes;
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, fixture_admitted, fixture_config, seed_fixture_system_admin_at,
    test_app_context, test_signing_keys,
};
use tower::ServiceExt;

use crate::served::scheduler_routes;

async fn context() -> std::sync::Arc<AppContext> {
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;
    ctx.db_pool().pool().close().await;
    ctx.db_pool().write_pool().close().await;
    ctx
}

async fn context_serving(root: ActiveServicesRoot) -> std::sync::Arc<AppContext> {
    let bootstrap = ensure_test_bootstrap();
    let boot = BootContext::new(
        std::sync::Arc::clone(bootstrap.boot.loaded_profile()),
        std::sync::Arc::clone(bootstrap.boot.secrets()),
    );
    boot.install_config(fixture_config(&bootstrap.database_url))
        .expect("the fixture config installs");
    boot.install_services_root(root);
    seed_fixture_system_admin_at(&bootstrap.database_url)
        .await
        .expect("the fixture admin is seeded");
    let ctx = AppContextBuilder::new(boot, fixture_admitted())
        .with_signing_keys(test_signing_keys())
        .with_services(bootstrap.services.clone())
        .build()
        .await
        .expect("a context serving the installed services root builds");
    ctx.db_pool().pool().close().await;
    ctx.db_pool().write_pool().close().await;
    std::sync::Arc::new(ctx)
}

async fn refreshed(ctx: &AppContext, restart: bool) -> serde_json::Value {
    let response = scheduler_routes(ctx, services_routes(), req_ctx())
        .oneshot(
            Request::post(format!("/refresh?restart={restart}"))
                .body(Body::empty())
                .expect("the request builds"),
        )
        .await
        .expect("the route answers");
    assert_eq!(response.status(), StatusCode::OK, "the refresh succeeds");
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .expect("the body reads");
    serde_json::from_slice(&body).expect("the refresh answers JSON")
}

fn req_ctx() -> RequestContext {
    RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("admin").expect("valid AgentName"),
        Actor::user(UserId::new("00000000-0000-4000-8000-000000000001")),
    )
}

#[tokio::test]
async fn a_profile_without_sources_refreshes_to_an_unchanged_bundled_tree() {
    let ctx = context().await;

    let body = refreshed(&ctx, false).await;

    assert_eq!(
        body["changed"], false,
        "resolving to the baked tree is not a composition change"
    );
    assert!(
        body["composed_hash"].is_null(),
        "a baked tree has no composed hash"
    );
    assert!(
        body["sources"].as_array().is_none_or(Vec::is_empty),
        "a profile with no sources reports no source rows"
    );
    assert_eq!(body["restarting"], false);
}

#[tokio::test]
async fn restart_is_not_honoured_when_the_composition_did_not_change() {
    let ctx = context().await;

    let body = refreshed(&ctx, true).await;

    assert_eq!(
        body["restarting"], false,
        "restart=true must not bounce a process already serving the resolved tree"
    );

    let bounced = tokio::time::timeout(
        Duration::from_millis(500),
        ctx.shutdown_request().requested(),
    )
    .await;
    assert!(
        bounced.is_err(),
        "no restart was scheduled, so nothing may ask the process to shut down"
    );
}

#[tokio::test]
async fn the_services_operation_is_conferred_on_the_scheduler_alone() {
    let ctx = context().await;
    let kernel = ctx.kernel();
    let conferred = kernel
        .state()
        .conferral_of::<Arc<ServicesRefreshAuthority>>()
        .expect("the kernel confers the services operation");
    assert_eq!(conferred.holder.as_str(), "scheduler");
    assert_eq!(conferred.row, SERVICES_REFRESH_ROW.as_str());
    assert!(kernel.state().is_sealed::<Arc<ServicesRefreshAuthority>>());

    let reads = |owner: &str, standing| {
        kernel
            .route_scoped(&ExtensionId::new(owner), standing, &[])
            .get::<Arc<ServicesRefreshAuthority>>()
            .is_ok()
    };
    assert!(reads("scheduler", StandingTag::Core));
    assert!(!reads("scheduler", StandingTag::Install));
    assert!(!reads("gateway-http", StandingTag::Core));
    assert!(!reads("identity-http", StandingTag::Core));
    assert!(!reads("an-install", StandingTag::Install));
    assert!(
        kernel
            .runtime_state()
            .find::<Arc<ServicesRefreshAuthority>>()
            .is_none()
    );
}

#[test]
fn a_refresh_already_in_flight_is_refused_rather_than_queued() {
    let lock = RefreshLock::default();
    let held = lock
        .try_acquire()
        .expect("the first refresh takes the lock");
    assert!(
        lock.try_acquire().is_none(),
        "a second refresh while the first holds the lock is refused, not queued"
    );
    drop(held);
    assert!(lock.try_acquire().is_some());

    assert_eq!(
        capability_response(ServicesRefreshError::Busy).status(),
        StatusCode::CONFLICT,
        "the refused caller is told a refresh is running"
    );
}

#[tokio::test]
async fn a_composition_that_no_longer_resolves_is_a_change_and_restarts() {
    let baked = ensure_test_bootstrap().boot.require_services_root();
    let ctx = context_serving(ActiveServicesRoot {
        provenance: ServicesProvenance::Fetched {
            composed_hash: "composed-active".to_owned(),
            versions: std::collections::BTreeMap::new(),
        },
        ..baked
    })
    .await;
    assert_eq!(
        ctx.boot()
            .services_root()
            .and_then(|root| match &root.provenance {
                ServicesProvenance::Fetched { composed_hash, .. } => Some(composed_hash.as_str()),
                _ => None,
            }),
        Some("composed-active"),
        "the context serves the fetched composition the test installed"
    );

    let body = refreshed(&ctx, true).await;

    assert_eq!(
        body["changed"], true,
        "a running instance whose sources no longer compose is serving a different tree"
    );
    assert_eq!(
        body["restarting"], true,
        "restart=true on a change schedules a bounce"
    );

    let bounced =
        tokio::time::timeout(Duration::from_secs(5), ctx.shutdown_request().requested()).await;
    assert!(
        bounced.is_ok(),
        "the scheduled restart never asked the process to shut down"
    );
}
