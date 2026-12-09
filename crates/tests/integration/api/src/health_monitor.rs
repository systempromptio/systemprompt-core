//! Coverage for the process health monitor, health checker, and health summary
//! aggregation.
//!
//! Drives [`ProcessMonitor`] against the fixture database: lifecycle
//! (start/stop/drop/double-start), on-demand
//! [`ProcessMonitor::health_check_all`] over live and dead PIDs, and the
//! background monitoring loop that marks a vanished PID's service `error`,
//! awaited through [`ProcessMonitor::completed_cycles`]. Also
//! exercises [`HealthChecker`] retries against a `wiremock` upstream and the
//! [`HealthSummary`] / [`ModuleHealth`] arithmetic.

use std::process::Command;
use std::time::Duration;

use systemprompt_api::services::health::{
    HealthChecker, HealthSummary, ModuleHealth, ProcessMonitor,
};
use systemprompt_database::{CreateServiceInput, ServiceModule, ServiceRepository, ServiceStatus};
use systemprompt_identifiers::{InstanceId, ServiceName, SpawnNonce};
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::common::setup_ctx;
use systemprompt_test_fixtures::{unique_instance, unique_name};

async fn register_running(
    pool: &systemprompt_database::DbPool,
    name: &str,
    module: ServiceModule,
    pid: Option<i32>,
    instance: &InstanceId,
) -> anyhow::Result<()> {
    let repo = ServiceRepository::new(pool, instance.clone());
    let name = ServiceName::new(name);
    repo.create_service(CreateServiceInput {
        name: &name,
        module_name: module,
        status: ServiceStatus::Running,
        port: 0,
        binary_mtime: None,
    })
    .await?;
    if let Some(pid) = pid {
        repo.update_service_pid(module, &name, pid, &SpawnNonce::generate())
            .await?;
    }
    Ok(())
}

fn dead_pid() -> i32 {
    let mut child = Command::new("sleep")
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

#[tokio::test]
async fn monitor_lifecycle_start_stop_and_double_start() -> anyhow::Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let mut monitor = ProcessMonitor::new(ServiceRepository::new(&pool, unique_instance()));
    assert!(!monitor.is_running());

    monitor.start();
    assert!(monitor.is_running());

    monitor.start();
    assert!(monitor.is_running());

    monitor.stop();
    assert!(!monitor.is_running());

    monitor.stop();
    assert!(!monitor.is_running());
    Ok(())
}

#[tokio::test]
async fn monitor_drop_aborts_running_loop() -> anyhow::Result<()> {
    let (pool, _ctx) = setup_ctx().await?;
    let mut monitor = ProcessMonitor::with_interval(
        ServiceRepository::new(&pool, unique_instance()),
        Duration::from_secs(60),
    );
    monitor.start();
    assert!(monitor.is_running());
    drop(monitor);
    Ok(())
}

#[tokio::test]
async fn health_check_all_counts_live_pid_as_healthy() -> anyhow::Result<()> {
    let test_instance = unique_instance();
    let (pool, _ctx) = setup_ctx().await?;
    let name = unique_name("hc-live");
    let mut live = std::process::Command::new("sleep").arg("30").spawn()?;
    let live_pid = i32::try_from(live.id())?;
    register_running(
        &pool,
        &name,
        ServiceModule::Agent,
        Some(live_pid),
        &test_instance,
    )
    .await?;

    let monitor = ProcessMonitor::new(ServiceRepository::new(&pool, test_instance.clone()));
    let summary = monitor.health_check_all().await;
    live.kill()?;
    live.wait()?;
    let summary = summary?;

    assert!(summary.total_healthy() >= 1, "a live PID should be healthy");
    assert!(
        summary.modules.contains_key("agent"),
        "agent module present in summary"
    );
    Ok(())
}

#[tokio::test]
async fn health_check_all_counts_dead_pid_as_crashed() -> anyhow::Result<()> {
    let test_instance = unique_instance();
    let (pool, _ctx) = setup_ctx().await?;
    let name = unique_name("hc-dead");
    register_running(
        &pool,
        &name,
        ServiceModule::Mcp,
        Some(dead_pid()),
        &test_instance,
    )
    .await?;

    let monitor = ProcessMonitor::new(ServiceRepository::new(&pool, test_instance.clone()));
    let summary = monitor.health_check_all().await?;

    let health = summary.modules.get("mcp").copied().unwrap_or_default();
    assert!(
        health.crashed >= 1,
        "dead PID marked crashed for its module"
    );
    Ok(())
}

#[tokio::test]
async fn monitor_loop_marks_vanished_service_as_error() -> anyhow::Result<()> {
    let test_instance = unique_instance();
    let (pool, _ctx) = setup_ctx().await?;
    let name = unique_name("loop-dead");
    register_running(
        &pool,
        &name,
        ServiceModule::Agent,
        Some(dead_pid()),
        &test_instance,
    )
    .await?;

    let mut monitor = ProcessMonitor::with_interval(
        ServiceRepository::new(&pool, test_instance.clone()),
        Duration::from_millis(50),
    );
    let mut cycles = monitor.completed_cycles();
    monitor.start();
    tokio::time::timeout(Duration::from_secs(10), cycles.wait_for(|done| *done >= 1))
        .await
        .expect("monitor completes a cycle")?;

    let repo = ServiceRepository::new(&pool, test_instance.clone());
    let status = repo
        .find_service_by_name(ServiceModule::Agent, &ServiceName::new(name))
        .await?
        .map(|svc| svc.status);
    monitor.stop();

    assert_eq!(
        status,
        Some(ServiceStatus::Error),
        "monitor loop should mark vanished PID error"
    );
    Ok(())
}

#[tokio::test]
async fn health_checker_succeeds_on_200() -> anyhow::Result<()> {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let checker = HealthChecker::new(format!("{}/health", server.uri()))
        .with_max_retries(2)
        .with_retry_delay(Duration::from_millis(10));
    checker.check().await?;
    Ok(())
}

#[tokio::test]
async fn health_checker_fails_after_retries_on_500() -> anyhow::Result<()> {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let checker = HealthChecker::new(format!("{}/health", server.uri()))
        .with_max_retries(2)
        .with_retry_delay(Duration::from_millis(10));
    assert!(checker.check().await.is_err(), "500 upstream must fail");
    Ok(())
}

#[tokio::test]
async fn health_checker_bounds_transport_retries_then_recovers_on_same_endpoint()
-> anyhow::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    // Why: macOS silently drops a SYN aimed at a bound socket that is not
    // listening, where Linux answers RST; a released port refuses on both.
    let address = systemprompt_test_fixtures::ReservedPort::loopback().addr();
    let checker = HealthChecker::new(format!("http://{address}/health"))
        .with_max_retries(2)
        .with_retry_delay(Duration::ZERO);

    let error = tokio::time::timeout(Duration::from_secs(5), checker.check())
        .await
        .expect("refused transport attempts remain bounded")
        .expect_err("a released port refuses connections");
    assert!(
        error.to_string().contains("failed after 2 attempts"),
        "{error:#}"
    );

    let socket = tokio::net::TcpSocket::new_v4()?;
    socket.set_reuseaddr(true)?;
    socket.bind(address)?;
    let listener = socket.listen(1)?;
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await?;
        let mut request = [0_u8; 1024];
        let read = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut request))
            .await
            .map_err(std::io::Error::other)??;
        assert!(request[..read].starts_with(b"GET /health HTTP/1.1"));
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await?;
        Ok::<_, std::io::Error>(())
    });

    tokio::time::timeout(Duration::from_secs(5), checker.check())
        .await
        .expect("repaired endpoint responds within the bound")?;
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .expect("owned server completes")??;
    Ok(())
}

#[test]
fn health_summary_arithmetic_and_flags() {
    let mut summary = HealthSummary::default();
    assert!(summary.is_all_healthy());
    assert_eq!(summary.total_healthy(), 0);
    assert_eq!(summary.total_crashed(), 0);

    summary.modules.insert(
        "a".to_owned(),
        ModuleHealth {
            healthy: 2,
            crashed: 0,
        },
    );
    let mut b = ModuleHealth {
        healthy: 1,
        crashed: 0,
    };
    b += ModuleHealth {
        healthy: 0,
        crashed: 3,
    };
    summary.modules.insert("b".to_owned(), b);

    assert_eq!(summary.total_healthy(), 3);
    assert_eq!(summary.total_crashed(), 3);
    assert!(!summary.is_all_healthy());
}
