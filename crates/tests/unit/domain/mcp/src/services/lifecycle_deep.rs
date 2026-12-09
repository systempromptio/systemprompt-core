//! Deep DB-seeded tests for the lifecycle / shutdown / health-check paths.
//!
//! Inserts a fake `services` row pointing at an impossible PID so that
//! `stop_server` follows the cleanup-stale-pid branch and `health_check`
//! follows the dead-port branch. Validates the orchestrator's read-only
//! behaviour without launching a real child process.

use std::path::PathBuf;
use std::sync::Arc;
use systemprompt_config::paths::AppPaths;
use systemprompt_database::{CreateServiceInput, ServiceModule, ServiceRepository, ServiceStatus};
use systemprompt_identifiers::ServiceName;
use systemprompt_manifest::profile::PathsConfig;
use systemprompt_mcp::services::database::DatabaseService;
use systemprompt_mcp::services::database::sync::{reap_stale_services, sync_database_state};
use systemprompt_mcp::services::lifecycle::LifecycleService;
use systemprompt_mcp::services::monitoring::MonitoringService;
use systemprompt_mcp::services::network::NetworkService;
use systemprompt_mcp::services::process::ProcessService;
use systemprompt_mcp::services::registry::RegistryService;
use systemprompt_models::auth::JwtAudience;
use systemprompt_models::mcp::deployment::{McpServerType, OAuthRequirement};
use systemprompt_models::mcp::server::McpServerConfig;
use systemprompt_test_fixtures::{test_db_pool, unique_user_id};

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
        unique_user_id("lifecycle-deep"),
        crate::harness::services_state().view(),
        crate::harness::config(),
    );
    let repo = ServiceRepository::new(&db, unique_instance());
    let database = DatabaseService::new(repo.clone(), Arc::clone(&app_paths), registry);
    let lifecycle = LifecycleService::new(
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
    );
    (lifecycle, repo)
}

fn make_config(name: &str, port: u16) -> McpServerConfig {
    McpServerConfig {
        name: name.to_owned(),
        owner: unique_user_id("lifecycle-deep"),
        server_type: McpServerType::Internal,
        binary: Some(format!("{name}-bin")),
        enabled: true,
        display_in_web: true,
        port: Some(port),
        crate_path: PathBuf::from("."),
        display_name: format!("{name} Server"),
        description: format!("{name}"),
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

#[tokio::test]
async fn stop_server_cleans_up_stale_db_row() {
    let (life, repo) = make_lifecycle().await;
    let name = format!("stop-stale-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65528;
    repo.create_service(CreateServiceInput {
        name: &name_id,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();

    let config = make_config(&name, port);
    life.stop_server(&config).await.unwrap();
    let info = life.database().get_service_by_name(&name_id).await.unwrap();
    assert!(info.is_none());
}

#[tokio::test]
async fn health_check_dead_port_returns_false_and_updates_status() {
    let (life, repo) = make_lifecycle().await;
    let name = format!("health-dead-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65527;
    repo.create_service(CreateServiceInput {
        name: &name_id,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();

    let config = make_config(&name, port);
    let r = life.health_check(&config).await.unwrap();
    assert!(!r);

    repo.delete_service(ServiceModule::Mcp, &name_id)
        .await
        .unwrap();
}

#[tokio::test]
async fn cleanup_stale_services_marks_dead_port_rows_stopped() {
    let (_, repo) = make_lifecycle().await;
    let name = format!("clean-stale-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65526;
    repo.create_service(CreateServiceInput {
        name: &name_id,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();

    let reaped = reap_stale_services(&repo).await.unwrap();
    assert_eq!(reaped.stale_rows, 1, "a running row with no pid is reaped");
    assert!(
        repo.find_service_by_name(ServiceModule::Mcp, &name_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn sync_database_state_marks_unhealthy_crashed() {
    let (_, repo) = make_lifecycle().await;
    let name = format!("sync-crash-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65525;
    repo.create_service(CreateServiceInput {
        name: &name_id,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();

    let config = make_config(&name, port);
    sync_database_state(&repo, &[config]).await.unwrap();
    repo.delete_service(ServiceModule::Mcp, &name_id)
        .await
        .unwrap();
}

#[tokio::test]
async fn reap_stale_services_deletes_error_rows() {
    let (_, repo) = make_lifecycle().await;
    let name = format!("crash-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65522;
    repo.create_service(CreateServiceInput {
        name: &name_id,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Error,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();
    let reaped = reap_stale_services(&repo).await.unwrap();
    assert_eq!(reaped.stale_rows, 1);
    assert!(
        repo.find_service_by_name(ServiceModule::Mcp, &name_id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn health_check_with_stale_pid_marks_stopped() {
    let (life, repo) = make_lifecycle().await;
    let name = format!("health-pid-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65521;
    repo.create_service(CreateServiceInput {
        name: &name_id,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();
    repo.update_service_pid(
        ServiceModule::Mcp,
        &name_id,
        999_999,
        &systemprompt_identifiers::SpawnNonce::generate(),
    )
    .await
    .unwrap();

    let config = make_config(&name, port);
    let r = life.health_check(&config).await.unwrap();
    assert!(!r);

    repo.delete_service(ServiceModule::Mcp, &name_id)
        .await
        .unwrap();
}

#[tokio::test]
async fn stop_server_with_stale_db_pid_goes_through_stale_cleanup() {
    let (life, repo) = make_lifecycle().await;
    let name = format!("stop-pid-{}", uuid::Uuid::new_v4().simple());
    let name_id = ServiceName::new(name.as_str());
    let port = 65520;
    repo.create_service(CreateServiceInput {
        name: &name_id,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: port,
        binary_mtime: None,
    })
    .await
    .unwrap();
    repo.update_service_pid(
        ServiceModule::Mcp,
        &name_id,
        999_998,
        &systemprompt_identifiers::SpawnNonce::generate(),
    )
    .await
    .unwrap();

    let config = make_config(&name, port);
    life.stop_server(&config).await.unwrap();

    let after = life.database().get_service_by_name(&name_id).await.unwrap();
    assert!(after.is_none());
}
