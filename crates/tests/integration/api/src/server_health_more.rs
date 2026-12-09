//! Coverage for the health endpoints, the byte/`/proc` formatting helpers, the
//! scheduler-health record, the stale-service reconciliation predicate, and the
//! shutdown child-termination sweep.
//!
//! The reconciliation-cleanup and shutdown tests seed `services` rows with dead
//! or bogus PIDs, so this suite must run in the `scheduler-services-db` serial
//! nextest group to avoid clobbering parallel service-table tests.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use axum::routing::get;
use std::sync::Arc;
use std::time::Duration;
use systemprompt_api::services::server::health::human_bytes;
use systemprompt_api::services::server::health_detail::handle_health_detail;
use systemprompt_api::services::server::lifecycle::reconciliation::cleanup_stale_service_entries;
use systemprompt_api::services::server::{
    ReadinessState, SchedulerHealth, handle_health, shutdown,
};
use systemprompt_database::{CreateServiceInput, ServiceRepository};
use systemprompt_identifiers::{ServiceName, SpawnNonce};
use systemprompt_manifest::profile::ShutdownConfig;
use systemprompt_manifest::services::{ServiceModule, ServiceStatus};
use systemprompt_runtime::{AppContext, ShutdownRequest};
use systemprompt_test_fixtures::AppContextSeeds as _;
use tower::ServiceExt;
use uuid::Uuid;

use super::common::setup_ctx;

fn dead_pid() -> i32 {
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .expect("spawn sleep");
    let pid = child.id() as i32;
    child.kill().expect("kill child");
    let status = child.wait().expect("reap child");
    assert!(
        !status.success(),
        "the killed child exited on its own: {status}"
    );
    pid
}

async fn seed_mcp_service(
    ctx: &AppContext,
    name: &str,
    status: ServiceStatus,
    pid: Option<i32>,
) -> anyhow::Result<()> {
    let repo = ServiceRepository::new(ctx.db_pool(), ctx.config().instance_id.clone());
    let name = ServiceName::new(name);
    repo.create_service(CreateServiceInput {
        name: &name,
        module_name: ServiceModule::Mcp,
        status,
        port: 0,
        binary_mtime: None,
    })
    .await?;
    if let Some(pid) = pid {
        repo.update_service_pid(ServiceModule::Mcp, &name, pid, &SpawnNonce::generate())
            .await?;
    }
    Ok(())
}

async fn seed_agent_service(
    ctx: &AppContext,
    name: &str,
    status: ServiceStatus,
    pid: Option<i32>,
) -> anyhow::Result<()> {
    let repo = ServiceRepository::new(ctx.db_pool(), ctx.config().instance_id.clone());
    let name = ServiceName::new(name);
    repo.create_service(CreateServiceInput {
        name: &name,
        module_name: ServiceModule::Agent,
        status,
        port: 0,
        binary_mtime: None,
    })
    .await?;
    if let Some(pid) = pid {
        repo.update_service_pid(ServiceModule::Agent, &name, pid, &SpawnNonce::generate())
            .await?;
    }
    Ok(())
}

#[test]
fn human_bytes_scales_units() {
    assert_eq!(human_bytes(0), "0.0 B");
    assert_eq!(human_bytes(1024), "1.0 KB");
    assert_eq!(human_bytes(1024 * 1024), "1.0 MB");
    assert_eq!(human_bytes(5 * 1024 * 1024 * 1024), "5.0 GB");
}

#[test]
fn scheduler_health_records_the_latest_degraded_set() {
    let health = SchedulerHealth::new();
    assert!(health.degraded().is_empty());
    health.record(Vec::new());
    assert!(health.degraded().is_empty());
}

#[tokio::test]
async fn cleanup_removes_stale_mcp_rows() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let name = format!("stale-mcp-{}", Uuid::new_v4().simple());
    seed_mcp_service(&ctx, &name, ServiceStatus::Error, None).await?;

    let deleted = cleanup_stale_service_entries(&ctx, None).await?;
    assert!(deleted >= 1, "the error-status row must be swept");

    let repo = ServiceRepository::new(ctx.db_pool(), ctx.config().instance_id.clone());
    assert!(
        repo.find_service_by_name(ServiceModule::Mcp, &ServiceName::new(name.as_str()))
            .await?
            .is_none(),
        "stale row is gone"
    );
    Ok(())
}

#[tokio::test]
async fn shutdown_drain_clears_dead_and_recycled_children() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let dead = format!("dead-mcp-{}", Uuid::new_v4().simple());
    let recycled = format!("recycled-mcp-{}", Uuid::new_v4().simple());
    seed_mcp_service(&ctx, &dead, ServiceStatus::Running, Some(dead_pid())).await?;
    let mut foreign = std::process::Command::new("sleep").arg("30").spawn()?;
    seed_mcp_service(
        &ctx,
        &recycled,
        ServiceStatus::Running,
        Some(i32::try_from(foreign.id())?),
    )
    .await?;

    shutdown::terminate_children(&ctx).await?;
    let foreign_survived = foreign.try_wait()?.is_none();
    foreign.kill()?;
    foreign.wait()?;
    assert!(foreign_survived, "an unmarked live pid is never signalled");

    let repo = ServiceRepository::new(ctx.db_pool(), ctx.config().instance_id.clone());
    let recycled_row = repo
        .find_service_by_name(ServiceModule::Mcp, &ServiceName::new(recycled.as_str()))
        .await?
        .expect("recycled row still present");
    assert_ne!(
        recycled_row.status,
        ServiceStatus::Running,
        "a live non-child pid is cleared, not signalled"
    );

    shutdown::drain(&ctx, None).await?;
    Ok(())
}

#[tokio::test(start_paused = true)]
async fn drain_grace_bounds_the_drain_and_not_the_server() {
    let deadline = ShutdownConfig::default().stream_drain_deadline();

    // Never signalled: the guard must not be a deadline on healthy serving.
    let readiness = Arc::new(ReadinessState::new());
    let unsignalled = tokio::time::timeout(
        deadline * 3,
        shutdown::join_within_drain_grace(
            std::future::pending::<anyhow::Result<()>>(),
            &ShutdownRequest::default(),
            &ShutdownConfig::default(),
            &systemprompt_traits::StreamDrain::default(),
            &readiness,
        ),
    )
    .await;
    assert!(
        unsignalled.is_err(),
        "an unsignalled server must keep serving, not tear itself down"
    );

    // Signalled, then wedged: the drain is abandoned rather than the process.
    // The signal is spawned rather than sent inline because the guard
    // subscribes on first poll, and a broadcast delivers nothing sent earlier.
    let streams = systemprompt_traits::StreamDrain::default();
    let watched = streams.clone();
    let wedged_readiness = Arc::clone(&readiness);
    let wedged = tokio::spawn(async move {
        shutdown::join_within_drain_grace(
            std::future::pending::<anyhow::Result<()>>(),
            &ShutdownRequest::default(),
            &ShutdownConfig::default(),
            &watched,
            &wedged_readiness,
        )
        .await
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    readiness.signal_shutdown();

    let result = tokio::time::timeout(deadline * 3, wedged)
        .await
        .expect("a wedged drain must be abandoned once shutdown is signalled")
        .expect("join task panicked");
    assert!(
        result.is_ok(),
        "abandoning a wedged drain must not fail the run loop"
    );
    assert!(
        streams.is_ending(),
        "open streams are told to end once the drain runs out"
    );
}

#[tokio::test(start_paused = true)]
async fn drain_grace_leaves_room_for_child_termination() {
    let timings = ShutdownConfig::default();
    assert!(
        timings.forced_exit_grace() > timings.child_grace(),
        "a backstop that fires before the child grace would strand every child"
    );

    let served = shutdown::join_within_drain_grace(
        async { Ok(()) },
        &ShutdownRequest::default(),
        &ShutdownConfig::default(),
        &systemprompt_traits::StreamDrain::default(),
        &ReadinessState::new(),
    )
    .await;
    assert!(served.is_ok(), "a clean drain returns the serve result");
}

#[tokio::test]
async fn cleanup_sweeps_stale_agent_row_and_keeps_non_stale_mcp() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let stale_agent = format!("stale-agent-{}", Uuid::new_v4().simple());
    let live_mcp = format!("live-mcp-{}", Uuid::new_v4().simple());
    seed_agent_service(&ctx, &stale_agent, ServiceStatus::Error, None).await?;
    seed_mcp_service(&ctx, &live_mcp, ServiceStatus::Starting, None).await?;

    let deleted = cleanup_stale_service_entries(&ctx, None).await?;
    assert!(deleted >= 1, "the stale agent row must be swept");

    let repo = ServiceRepository::new(ctx.db_pool(), ctx.config().instance_id.clone());
    assert!(
        repo.find_service_by_name(
            ServiceModule::Agent,
            &ServiceName::new(stale_agent.as_str())
        )
        .await?
        .is_none(),
        "stale agent row is gone"
    );
    assert!(
        repo.find_service_by_name(ServiceModule::Mcp, &ServiceName::new(live_mcp.as_str()))
            .await?
            .is_some(),
        "non-stale (starting) mcp row is retained"
    );
    Ok(())
}

async fn body_json(app: Router, uri: &str) -> (StatusCode, serde_json::Value) {
    let resp = app
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .expect("response");
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), 1 << 20).await.expect("body");
    let value = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, value)
}

#[tokio::test]
async fn handle_health_is_degraded_until_the_event_relay_listens() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = Router::new()
        .route("/health", get(handle_health))
        .layer(axum::Extension(Arc::new(SchedulerHealth::new())))
        .with_state((*ctx).clone());
    let (status, body) = body_json(app, "/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "degraded");
    assert_eq!(body["events"]["relay"], "not_started");
    Ok(())
}

#[tokio::test]
async fn handle_health_reports_healthy_with_a_listening_relay() -> anyhow::Result<()> {
    let db = systemprompt_test_fixtures::DisposableDb::with_schema("api_health_applied").await;
    systemprompt_test_fixtures::record_plane_applied(&db.test_pool().await, "governance").await?;
    let ctx = systemprompt_test_fixtures::test_app_context(db.url()).await;
    assert!(
        ctx.event_bridge().start(),
        "a fresh fixture context has no relay"
    );
    let listening = tokio::time::timeout(Duration::from_secs(10), ctx.event_bridge().listening())
        .await
        .expect("the relay starts listening within 10s");
    assert!(listening, "the relay stopped before it was listening");
    let app = Router::new()
        .route("/health", get(handle_health))
        .layer(axum::Extension(Arc::new(SchedulerHealth::new())))
        .with_state((*ctx).clone());
    let (status, body) = body_json(app, "/health").await;
    ctx.event_bridge().shutdown().await;
    drop(ctx);
    db.drop_now().await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "healthy", "{body}");
    Ok(())
}

#[tokio::test]
async fn handle_health_detail_reports_checks() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = Router::new()
        .route("/health/detail", get(handle_health_detail))
        .with_state((*ctx).clone());
    let (status, body) = body_json(app, "/health/detail").await;
    assert!(status == StatusCode::OK || status == StatusCode::SERVICE_UNAVAILABLE);
    assert!(body["checks"]["database"].is_object());
    let extensions = &body["checks"]["extensions"];
    assert_eq!(
        extensions["status"], "degraded",
        "a route without the readiness layer must not report extensions healthy: {extensions}"
    );
    assert_ne!(body["status"], "healthy", "{body}");
    Ok(())
}

#[tokio::test]
async fn health_detail_reports_each_enabled_extension_readiness_check() -> anyhow::Result<()> {
    let (_pool, ctx) = setup_ctx().await?;
    let app = systemprompt_api::services::server::authenticated_discovery_router(&ctx)?;
    let (status, body) = body_json(app, "/api/v1/health/detail").await;
    assert!(status == StatusCode::OK || status == StatusCode::SERVICE_UNAVAILABLE);
    let extensions = body["checks"]["extensions"]
        .as_array()
        .unwrap_or_else(|| panic!("extension readiness is an array: {body}"));
    let expected: usize = ctx
        .admitted()
        .built()
        .members()
        .map(|member| member.sink.readiness().len())
        .sum();
    assert_eq!(extensions.len(), expected, "{body}");
    let notifications = &body["checks"]["notifications"];
    assert_eq!(notifications["status"], "healthy", "{notifications}");
    assert!(notifications["state"].is_string(), "{notifications}");
    assert!(notifications["pending"].is_i64(), "{notifications}");
    assert!(
        notifications
            .as_object()
            .is_some_and(|entry| entry.contains_key("oldest_seconds")),
        "{notifications}"
    );
    Ok(())
}
