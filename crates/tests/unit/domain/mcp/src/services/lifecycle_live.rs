//! Lifecycle paths that need a live endpoint or a live child process: the
//! healthy/unhealthy health-check verdicts, graceful shutdown of a running
//! PID, and the restart clean-state sweep.

use std::path::PathBuf;
use std::sync::Arc;
use systemprompt_config::paths::AppPaths;
use systemprompt_database::{CreateServiceInput, ServiceModule, ServiceRepository, ServiceStatus};
use systemprompt_identifiers::ServiceName;
use systemprompt_loader::subprocess;
use systemprompt_manifest::profile::PathsConfig;
use systemprompt_mcp::services::database::DatabaseService;
use systemprompt_mcp::services::lifecycle::LifecycleService;
use systemprompt_mcp::services::monitoring::MonitoringService;
use systemprompt_mcp::services::network::NetworkService;
use systemprompt_mcp::services::process::ProcessService;
use systemprompt_mcp::services::registry::RegistryService;
use systemprompt_models::auth::JwtAudience;
use systemprompt_models::mcp::deployment::{McpServerType, OAuthRequirement};
use systemprompt_models::mcp::server::McpServerConfig;
use systemprompt_test_fixtures::{test_db_pool, unique_user_id};
use wiremock::MockServer;

use crate::harness::{default_tools_json, mount_mcp_endpoint};
use systemprompt_test_fixtures::unique_instance;

async fn make_lifecycle() -> (LifecycleService, ServiceRepository) {
    let db = test_db_pool().await;
    let paths = PathsConfig {
        root: None,
        system: "/tmp".to_string(),
        services: "/tmp".to_string(),
        bin: "/tmp".to_string(),
        web_path: Some("/tmp".to_string()),
        storage: Some("/tmp".to_string()),
        geoip_database: None,
        shipped_files: None,
        data: None,
    };
    let app_paths = Arc::new(
        AppPaths::from_profile(
            &paths,
            systemprompt_manifest::PathResolution::Canonicalize,
            None,
        )
        .expect("app paths"),
    );
    let registry = RegistryService::new(
        unique_user_id("lifecycle-live"),
        crate::harness::services_state().view(),
        crate::harness::config(),
    );
    let repo = ServiceRepository::new(&db, unique_instance());
    let database = DatabaseService::new(repo.clone(), Arc::clone(&app_paths), registry);
    (
        LifecycleService::new(
            ProcessService::new(
                systemprompt_test_fixtures::test_spawner(),
                crate::harness::config(),
                systemprompt_test_fixtures::ensure_test_secrets_bootstrap(),
                systemprompt_test_fixtures::fixture_verification_keys(),
            ),
            NetworkService::new(),
            database,
            MonitoringService::new(systemprompt_test_fixtures::fixture_health_probe()),
            app_paths,
        ),
        repo,
    )
}

fn make_config(name: &str, port: u16) -> McpServerConfig {
    McpServerConfig {
        name: name.to_owned(),
        owner: unique_user_id("lifecycle-live"),
        server_type: McpServerType::Internal,
        binary: Some(format!("{name}-bin")),
        enabled: true,
        display_in_web: true,
        port: Some(port),
        crate_path: PathBuf::from("."),
        display_name: format!("{name} Server"),
        description: name.to_owned(),
        capabilities: vec![],
        schemas: vec![],
        oauth: OAuthRequirement {
            required: false,
            scopes: vec![],
            audience: JwtAudience::Mcp,
            client_id: None,
            ema: false,
            service_only: false,
        },
        tools: Default::default(),
        model_config: None,
        env_vars: vec![],
        secrets: Vec::new(),
        version: "0.0.1".to_owned(),
        host: "127.0.0.1".to_owned(),
        module_name: "mcp".to_owned(),
        protocol: "mcp".to_owned(),
        remote_endpoint: String::new(),
        external_auth: None,
        headers: Default::default(),
    }
}

async fn seed_service(repo: &ServiceRepository, name: &ServiceName, port: u16) {
    repo.create_service(CreateServiceInput {
        name,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn health_check_live_mcp_endpoint_reports_healthy() {
    let (life, repo) = make_lifecycle().await;
    let mock = MockServer::start().await;
    mount_mcp_endpoint(&mock, default_tools_json()).await;
    let port = mock.address().port();

    let name = format!("hc-live-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    seed_service(&repo, &name_id, port).await;

    let healthy = life.health_check(&make_config(&name, port)).await.unwrap();

    let status = repo
        .find_service_by_name(ServiceModule::Mcp, &name_id)
        .await
        .unwrap()
        .unwrap()
        .status;
    repo.delete_service(ServiceModule::Mcp, &name_id)
        .await
        .unwrap();

    assert!(healthy);
    assert_eq!(status, ServiceStatus::Running);
}

const MARKER_HELPER: &str = "services::lifecycle_live::marker_helper";

#[test]
#[ignore = "re-executed as a child process by stop_server_terminates_registered_live_child"]
fn marker_helper() {
    systemprompt_test_fixtures::announce_helper_ready();
    std::thread::sleep(std::time::Duration::from_secs(30));
}

#[tokio::test]
async fn stop_server_terminates_registered_live_child_and_finalizes_row() {
    let (life, repo) = make_lifecycle().await;

    let name = format!("stop-live-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65401;
    let marked = systemprompt_test_fixtures::spawn_marked_child(MARKER_HELPER, &name);

    seed_service(&repo, &name_id, port).await;
    repo.update_service_pid(
        ServiceModule::Mcp,
        &name_id,
        i32::try_from(marked.pid()).unwrap(),
        &marked.nonce,
    )
    .await
    .unwrap();

    life.stop_server(&make_config(&name, port)).await.unwrap();

    let row = repo
        .find_service_by_name(ServiceModule::Mcp, &name_id)
        .await
        .unwrap()
        .unwrap();
    repo.delete_service(ServiceModule::Mcp, &name_id)
        .await
        .unwrap();

    assert_eq!(row.status, ServiceStatus::Stopped);
    assert!(row.pid.is_none());
    assert!(!subprocess::is_running(marked.pid()).await);
}

#[tokio::test]
async fn restart_server_sweeps_stale_running_row_then_fails_on_missing_binary() {
    let (life, repo) = make_lifecycle().await;

    let name = format!("restart-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65402;
    seed_service(&repo, &name_id, port).await;

    let result = life.restart_server(&make_config(&name, port)).await;

    let row = repo
        .find_service_by_name(ServiceModule::Mcp, &name_id)
        .await
        .unwrap();
    if let Some(row) = &row {
        assert_ne!(row.status, ServiceStatus::Running);
    }
    repo.delete_service(ServiceModule::Mcp, &name_id).await.ok();

    assert!(result.is_err(), "startup cannot succeed without a binary");
}

#[tokio::test]
async fn health_check_non_mcp_listener_marks_service_error() {
    let (life, repo) = make_lifecycle().await;
    let mock = MockServer::start().await;
    let port = mock.address().port();

    let name = format!("hc-err-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    seed_service(&repo, &name_id, port).await;

    let healthy = life.health_check(&make_config(&name, port)).await.unwrap();

    let status = repo
        .find_service_by_name(ServiceModule::Mcp, &name_id)
        .await
        .unwrap()
        .unwrap()
        .status;
    repo.delete_service(ServiceModule::Mcp, &name_id)
        .await
        .unwrap();

    assert!(!healthy);
    assert_eq!(status, ServiceStatus::Error);
}
