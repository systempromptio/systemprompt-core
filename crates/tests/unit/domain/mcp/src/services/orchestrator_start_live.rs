//! The *successful* start path of the MCP orchestrator, which every other
//! orchestrator suite misses because their stub binaries never exist or never
//! listen: a spawnable stub that answers the MCP handshake on its configured
//! port lets `start_services` and `reconcile` run to completion, registering a
//! service row and publishing the started/completed events.

use std::sync::Arc;

use systemprompt_config::paths::AppPaths;
use systemprompt_database::{ServiceModule, ServiceRepository, ServiceStatus};
use systemprompt_identifiers::ServiceName;
use systemprompt_manifest::profile::PathsConfig;
use systemprompt_mcp::services::orchestrator::{McpEvent, McpOrchestrator};
use systemprompt_mcp::services::registry::RegistryService;
use systemprompt_test_fixtures::{TestBootstrap, test_db_pool, unique_user_id};

use crate::harness::{
    bootstrap_with_services, config_with_servers, install_stub_binary, internal_server_block,
    register_internal_extension,
};
use systemprompt_test_fixtures::{unique_instance, unique_name};

// Internal MCP servers are validated against the 5000-5999 range, so an
// ephemeral port would be rejected by config validation before any spawn.
fn mcp_range_port() -> u16 {
    systemprompt_test_fixtures::ReservedPort::in_range(5000..6000)
        .expect("no free port in the internal MCP range 5000-5999")
        .release_for_child()
}

fn profile_paths(bootstrap: &TestBootstrap) -> PathsConfig {
    PathsConfig {
        root: None,
        system: bootstrap.system_path.display().to_string(),
        services: bootstrap.services_path.display().to_string(),
        bin: bootstrap.bin_path.display().to_string(),
        web_path: None,
        storage: Some(bootstrap.storage_path.display().to_string()),
        geoip_database: None,
        shipped_files: None,
        data: None,
    }
}

struct LiveServer {
    orchestrator: McpOrchestrator,
    id: ServiceName,
    repo: ServiceRepository,
}

impl LiveServer {
    async fn teardown(&self) {
        let _ = self.orchestrator.stop_services(Some(self.id.clone())).await;
        let _ = self.repo.delete_service(ServiceModule::Mcp, &self.id).await;
    }
}

async fn live_server(prefix: &str) -> LiveServer {
    let name = unique_name(prefix);
    let db = test_db_pool().await;
    let bootstrap = bootstrap_with_services(&config_with_servers(&[internal_server_block(
        &name,
        mcp_range_port(),
    )]));
    register_internal_extension(bootstrap, &name);
    install_stub_binary(bootstrap, &name);

    let app_paths = Arc::new(
        AppPaths::from_profile(
            &profile_paths(bootstrap),
            systemprompt_manifest::PathResolution::Canonicalize,
            None,
        )
        .expect("app paths"),
    );
    let repo = ServiceRepository::new(&db, unique_instance());
    let orchestrator = McpOrchestrator::new(
        repo.clone(),
        app_paths,
        RegistryService::new(
            unique_user_id("orchestrator-start-live"),
            crate::harness::services_state().view(),
            crate::harness::config(),
        ),
        systemprompt_test_fixtures::fixture_mcp_spawn(),
    )
    .expect("orchestrator");

    LiveServer {
        orchestrator,
        id: ServiceName::new(name.as_str()),
        repo,
    }
}

#[tokio::test]
async fn start_services_registers_a_listening_server_and_publishes_started() {
    let live = live_server("startlive").await;
    let mut rx = live.orchestrator.subscribe_events();

    let result = live
        .orchestrator
        .start_services(Some(live.id.clone()))
        .await;
    let row = live
        .repo
        .find_service_by_name(ServiceModule::Mcp, &live.id)
        .await;
    live.teardown().await;

    result.expect("a listening stub starts cleanly");

    let row = row
        .expect("service lookup succeeds")
        .expect("a started server is registered");
    assert_eq!(row.status, ServiceStatus::Running);
    assert!(row.pid.is_some_and(|p| p > 0), "the pid is recorded");

    let mut saw_started = false;
    while let Ok(event) = rx.try_recv() {
        if let McpEvent::ServiceStarted {
            service_name,
            process_id,
            ..
        } = event
            && service_name == live.id
        {
            saw_started = true;
            assert!(
                process_id.is_some_and(|pid| pid > 0),
                "ServiceStarted carries the real pid"
            );
        }
    }
    assert!(saw_started, "a successful start publishes ServiceStarted");
}

#[tokio::test]
async fn reconcile_starts_a_listening_server_and_reports_completion() {
    let live = live_server("reclive").await;
    let mut rx = live.orchestrator.subscribe_events();

    let (tx, mut startup_rx) = systemprompt_traits::startup_channel();
    let result = live.orchestrator.reconcile_with_events(Some(&tx)).await;
    drop(tx);
    live.teardown().await;

    assert_eq!(result.expect("reconcile starts the stub"), 1);

    let mut saw_completed = false;
    while let Ok(event) = rx.try_recv() {
        if let McpEvent::ServiceStartCompleted {
            service_name,
            success,
            pid,
            error,
            ..
        } = event
            && service_name == live.id
        {
            saw_completed = true;
            assert!(success, "the start succeeded");
            assert!(pid.is_some_and(|p| p > 0), "the completion carries the pid");
            assert!(error.is_none());
        }
    }
    assert!(saw_completed, "reconcile publishes ServiceStartCompleted");

    let mut complete = None;
    while let Ok(event) = startup_rx.try_recv() {
        if let systemprompt_traits::StartupEvent::McpReconciliationComplete { running, required } =
            event
        {
            complete = Some((running, required));
        }
    }
    assert_eq!(
        complete,
        Some((1, 1)),
        "reconciliation reports one of one running"
    );
}

#[tokio::test]
async fn a_second_reconcile_kills_the_previous_process_and_starts_a_fresh_one() {
    let live = live_server("recidem").await;

    let first = live.orchestrator.reconcile().await;
    let first_pid = live
        .repo
        .find_service_by_name(ServiceModule::Mcp, &live.id)
        .await
        .ok()
        .flatten()
        .and_then(|r| r.pid);

    let second = live.orchestrator.reconcile().await;
    let second_pid = live
        .repo
        .find_service_by_name(ServiceModule::Mcp, &live.id)
        .await
        .ok()
        .flatten()
        .and_then(|r| r.pid);
    live.teardown().await;

    assert_eq!(first.expect("first reconcile starts"), 1);
    assert_eq!(second.expect("second reconcile restarts"), 1);

    let first_pid = first_pid.expect("first run registered a pid");
    let second_pid = second_pid.expect("second run registered a pid");
    assert_ne!(
        first_pid, second_pid,
        "reconcile restarts from a clean slate rather than adopting the old process"
    );
}

#[tokio::test]
async fn stop_services_terminates_a_running_server_and_publishes_stopped() {
    let live = live_server("stoplive").await;

    live.orchestrator
        .start_services(Some(live.id.clone()))
        .await
        .expect("stub starts");
    let mut rx = live.orchestrator.subscribe_events();

    let result = live.orchestrator.stop_services(Some(live.id.clone())).await;
    let row = live
        .repo
        .find_service_by_name(ServiceModule::Mcp, &live.id)
        .await;
    let _ = live.repo.delete_service(ServiceModule::Mcp, &live.id).await;

    result.expect("a running server stops cleanly");
    assert_ne!(
        row.expect("lookup succeeds").map(|r| r.status),
        Some(ServiceStatus::Running),
        "the stopped server is no longer marked running"
    );

    let mut saw_stopped = false;
    while let Ok(event) = rx.try_recv() {
        if let McpEvent::ServiceStopped { service_name, .. } = event
            && service_name == live.id
        {
            saw_stopped = true;
        }
    }
    assert!(saw_stopped, "stopping publishes ServiceStopped");
}

#[tokio::test]
async fn restart_services_replaces_the_running_process_and_reports_it() {
    let live = live_server("restartlive").await;

    live.orchestrator
        .start_services(Some(live.id.clone()))
        .await
        .expect("stub starts");
    let first_pid = live
        .repo
        .find_service_by_name(ServiceModule::Mcp, &live.id)
        .await
        .ok()
        .flatten()
        .and_then(|r| r.pid);

    let outcomes = live
        .orchestrator
        .restart_services(Some(live.id.clone()))
        .await;
    let second_pid = live
        .repo
        .find_service_by_name(ServiceModule::Mcp, &live.id)
        .await
        .ok()
        .flatten()
        .and_then(|r| r.pid);
    live.teardown().await;

    let outcomes = outcomes.expect("target listing succeeds");
    assert_eq!(outcomes.len(), 1, "one outcome per targeted server");
    assert_eq!(outcomes[0].service_name, live.id);
    assert!(
        outcomes[0].is_restarted(),
        "restart failed: {:?}",
        outcomes[0].result
    );

    let first_pid = first_pid.expect("first start registered a pid");
    let second_pid = second_pid.expect("restart registered a pid");
    assert_ne!(
        first_pid, second_pid,
        "restart replaces the process instead of only announcing it"
    );
}
