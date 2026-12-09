//! `ServiceResolver::resolve` — the lookup every proxied MCP request opens
//! with.
//!
//! It decides three different things from one row: that the database is
//! reachable, that the service is known, and that it is running. Each is a
//! distinct refusal the caller renders as a different status, so collapsing
//! any two of them loses the operator's diagnosis.

use systemprompt_api::services::proxy::ProxyError;
use systemprompt_api::services::proxy::resolver::ServiceResolver;
use systemprompt_database::{DbPool, ServiceModule};
use systemprompt_identifiers::{InstanceId, ServiceName};
use systemprompt_test_fixtures::{
    AppContextSeeds as _, ensure_test_bootstrap, test_app_context, test_db_pool, unique_name,
};

async fn live_pool() -> DbPool {
    ensure_test_bootstrap();
    test_db_pool().await
}

async fn seed_service(pool: &DbPool, instance: &InstanceId, name: &str, status: &str) {
    let inner = pool.pool();
    sqlx::query(
        "INSERT INTO services (instance_id, name, module_name, status, port, pid)
         VALUES ($4, $1, 'mcp', $2, 0, $3)
         ON CONFLICT (instance_id, module_name, name) DO UPDATE SET status = $2",
    )
    .bind(name)
    .bind(status)
    .bind(i32::try_from(std::process::id()).expect("pid fits in i32"))
    .bind(instance.as_str())
    .execute(inner.as_ref())
    .await
    .expect("seed the services row");
}

async fn delete_service(pool: &DbPool, name: &str) {
    let inner = pool.pool();
    sqlx::query("DELETE FROM services WHERE name = $1")
        .bind(name)
        .execute(inner.as_ref())
        .await
        .expect("clean up the services row");
}

#[tokio::test]
async fn an_unreachable_database_is_reported_as_a_database_error_not_a_missing_service() {
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;
    ctx.db_pool().pool().close().await;
    ctx.db_pool().write_pool().close().await;

    let error = ServiceResolver::resolve(
        ServiceModule::Mcp,
        &ServiceName::new("anything"),
        &ctx,
        None,
    )
    .await
    .map(|_| ())
    .expect_err("a closed pool cannot resolve a service");

    assert!(
        matches!(error, ProxyError::DatabaseError { .. }),
        "an outage must not be rendered as a 404 for the service; got {error:?}"
    );
}

#[tokio::test]
async fn a_service_no_row_names_is_reported_as_not_found() {
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;

    let error = ServiceResolver::resolve(
        ServiceModule::Mcp,
        &ServiceName::new(unique_name("absent")),
        &ctx,
        None,
    )
    .await
    .map(|_| ())
    .expect_err("an unregistered service cannot resolve");

    assert!(
        matches!(error, ProxyError::ServiceNotFound { .. }),
        "got {error:?}"
    );
}

#[tokio::test]
async fn a_registered_but_stopped_service_reports_the_status_that_refused_it() {
    let pool = live_pool().await;
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;
    let name = unique_name("stopped");
    seed_service(&pool, &ctx.config().instance_id, &name, "stopped").await;

    let error = ServiceResolver::resolve(ServiceModule::Mcp, &ServiceName::new(&name), &ctx, None)
        .await
        .map(|_| ())
        .expect_err("a stopped service cannot be proxied to");

    match error {
        ProxyError::ServiceNotRunning { service, status } => {
            assert_eq!(service, name);
            assert_eq!(
                status, "stopped",
                "the operator needs the status that refused the request, not a generic 503"
            );
        },
        other => panic!("expected ServiceNotRunning, got {other:?}"),
    }

    delete_service(&pool, &name).await;
}

// Why: `start_services` reports Ok when it started nothing — an unregistered
// name filters to an empty target list — so recursing on that Ok alone would
// spin forever on a row that never leaves `error` and exhaust the stack.
// The timeout is part of the assertion: such a recursion aborts the binary on
// stack overflow, and anything that merely hangs fails here rather than wedging
// the suite.
#[tokio::test]
async fn a_crashed_service_that_cannot_be_restarted_is_refused_rather_than_retried_forever() {
    let pool = live_pool().await;
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;
    let name = unique_name("crashed_unregistered");
    seed_service(&pool, &ctx.config().instance_id, &name, "error").await;

    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        ServiceResolver::resolve(ServiceModule::Mcp, &ServiceName::new(&name), &ctx, None),
    )
    .await
    .expect("resolve must terminate; retrying a restart that starts nothing never converges");

    let error = outcome
        .map(|_| ())
        .expect_err("a service that did not come back cannot be proxied to");

    match error {
        ProxyError::ServiceNotRunning { service, status } => {
            assert_eq!(service, name);
            assert_eq!(
                status, "error",
                "the refusal must report the status the row still holds, so the operator sees the \
                 service never came back"
            );
        },
        other => panic!("expected ServiceNotRunning, got {other:?}"),
    }

    delete_service(&pool, &name).await;
}

// Why: the restart path is only worth having if a service that genuinely comes
// back is proxied to instead of refused. The row is flipped to `running`
// inside the restart's settle window, which is what the re-read is there to
// observe.
#[tokio::test]
async fn a_crashed_service_that_comes_back_running_is_returned_to_the_caller() {
    let pool = live_pool().await;
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;
    let name = unique_name("crashed_recovers");
    seed_service(&pool, &ctx.config().instance_id, &name, "error").await;

    let flipper = {
        let pool = pool.clone();
        let instance = ctx.config().instance_id.clone();
        let name = name.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            seed_service(&pool, &instance, &name, "running").await;
        })
    };

    let resolved = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        ServiceResolver::resolve(ServiceModule::Mcp, &ServiceName::new(&name), &ctx, None),
    )
    .await
    .expect("resolve must terminate")
    .expect("a service that came back running must resolve");

    flipper.await.expect("the flipping task does not panic");

    assert_eq!(resolved.name.as_str(), name);
    assert_eq!(
        resolved.status,
        systemprompt_database::ServiceStatus::Running,
        "the re-read must hand back the recovered row, not the stale crashed one"
    );

    delete_service(&pool, &name).await;
}

// Why: the re-read after a restart is a second database round trip, and it has
// its own failure mode. An unreadable database there must not be reported as
// "the service is not running" — that would send an operator to the service
// logs for a database outage.
#[tokio::test]
async fn a_read_failure_on_the_restart_recheck_is_reported_as_a_database_error() {
    let pool = live_pool().await;
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;
    let name = unique_name("crashed_then_outage");
    seed_service(&pool, &ctx.config().instance_id, &name, "error").await;

    let closer = {
        let pool = std::sync::Arc::clone(ctx.db_pool());
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            pool.pool().close().await;
            pool.write_pool().close().await;
        })
    };

    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        ServiceResolver::resolve(ServiceModule::Mcp, &ServiceName::new(&name), &ctx, None),
    )
    .await
    .expect("resolve must terminate");

    closer.await.expect("the closing task does not panic");

    let error = outcome
        .map(|_| ())
        .expect_err("a resolve whose re-read cannot run has nothing to return");

    assert!(
        matches!(error, ProxyError::DatabaseError { .. }),
        "an outage during the re-check must stay a database error; got {error:?}"
    );
}

#[test]
fn stale_port_returns_none_when_db_matches_config() {
    use systemprompt_api::services::proxy::resolver::stale_port;
    assert_eq!(stale_port(5110, 5110), None);
}

#[test]
fn stale_port_returns_config_port_when_db_is_stale() {
    use systemprompt_api::services::proxy::resolver::stale_port;
    assert_eq!(stale_port(5310, 5110), Some(5110));
}

async fn seed_running(pool: &DbPool, instance: &InstanceId, name: &str, module: &str, port: i32) {
    let inner = pool.pool();
    sqlx::query(
        "INSERT INTO services (instance_id, name, module_name, status, port, pid)
         VALUES ($1, $2, $3, 'running', $4, $5)",
    )
    .bind(instance.as_str())
    .bind(name)
    .bind(module)
    .bind(port)
    .bind(i32::try_from(std::process::id()).expect("pid fits in i32"))
    .execute(inner.as_ref())
    .await
    .expect("seed the services row");
}

#[tokio::test]
async fn an_agent_and_an_mcp_server_sharing_a_name_resolve_to_their_own_rows() {
    let pool = live_pool().await;
    let boot = ensure_test_bootstrap();
    let ctx = test_app_context(&boot.database_url).await;
    let name = unique_name("shared");
    let instance = ctx.config().instance_id.clone();
    seed_running(&pool, &instance, &name, "mcp", 5911).await;
    seed_running(&pool, &instance, &name, "agent", 9153).await;

    let mcp = ServiceResolver::resolve(ServiceModule::Mcp, &ServiceName::new(&name), &ctx, None)
        .await
        .expect("the MCP route resolves the server");
    let agent =
        ServiceResolver::resolve(ServiceModule::Agent, &ServiceName::new(&name), &ctx, None)
            .await
            .expect("the agent route resolves the agent");

    assert_eq!((mcp.module_name, mcp.port), (ServiceModule::Mcp, 5911));
    assert_eq!(
        (agent.module_name, agent.port),
        (ServiceModule::Agent, 9153)
    );

    delete_service(&pool, &name).await;
}
