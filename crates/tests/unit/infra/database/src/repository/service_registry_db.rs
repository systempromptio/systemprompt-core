//! DB-backed tests for the instance scoping of `ServiceRepository`.
//!
//! Two repositories over one database, each bound to a different replica id,
//! register the same service name and must never see, alter or reap each
//! other's rows. Only the heartbeat reaper crosses instances.

use systemprompt_database::{CreateServiceInput, ServiceModule, ServiceRepository, ServiceStatus};
use systemprompt_identifiers::{InstanceId, ServiceName, SpawnNonce};
use systemprompt_manifest::profile::NodeRole;
use systemprompt_test_fixtures::LivePids;

use crate::services::db_helper::test_pool;
use systemprompt_test_fixtures::unique_name;

async fn two_repos() -> (ServiceRepository, ServiceRepository, sqlx::PgPool) {
    let db = test_pool().await;
    let pg = (*db.write_pool()).clone();
    let a = ServiceRepository::new(&db, InstanceId::new(unique_name("node_a")));
    let b = ServiceRepository::new(&db, InstanceId::new(unique_name("node_b")));
    (a, b, pg)
}

async fn register(repo: &ServiceRepository, name: &ServiceName, pid: i32) {
    repo.create_service(CreateServiceInput {
        name,
        module_name: ServiceModule::Mcp,
        status: ServiceStatus::Running,
        port: 5555,
        binary_mtime: None,
    })
    .await
    .expect("create service");
    repo.update_service_pid(ServiceModule::Mcp, name, pid, &SpawnNonce::generate())
        .await
        .expect("set pid");
}

async fn age_heartbeat(pg: &sqlx::PgPool, instance_id: &InstanceId, secs: i64) {
    sqlx::query(
        "UPDATE services SET heartbeat_at = CURRENT_TIMESTAMP - make_interval(secs => $2) WHERE \
         instance_id = $1",
    )
    .bind(instance_id.as_str())
    .bind(secs as f64)
    .execute(pg)
    .await
    .expect("age heartbeat");
}

#[tokio::test]
async fn same_name_on_two_instances_is_two_rows() {
    let (a, b, _pg) = two_repos().await;
    let name = ServiceName::new(unique_name("svc"));
    register(&a, &name, 111).await;
    register(&b, &name, 222).await;

    let seen_by_a = a
        .find_service_by_name(ServiceModule::Mcp, &name)
        .await
        .unwrap()
        .unwrap();
    let seen_by_b = b
        .find_service_by_name(ServiceModule::Mcp, &name)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(seen_by_a.pid, Some(111));
    assert_eq!(seen_by_b.pid, Some(222));
    assert_eq!(&seen_by_a.instance_id, a.instance_id());
    assert_eq!(&seen_by_b.instance_id, b.instance_id());

    let listed_by_a = a.list_mcp_services().await.unwrap();
    assert!(
        listed_by_a
            .iter()
            .all(|row| &row.instance_id == a.instance_id())
    );
    assert_eq!(listed_by_a.iter().filter(|row| row.name == name).count(), 1);
}

#[tokio::test]
async fn delete_and_stale_cleanup_never_touch_other_instances() {
    let (a, b, _pg) = two_repos().await;
    let name = ServiceName::new(unique_name("svc"));
    register(&a, &name, 111).await;
    register(&b, &name, 222).await;

    a.delete_service(ServiceModule::Mcp, &name).await.unwrap();
    assert!(
        a.find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        b.find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_some()
    );

    b.clear_service_pid(ServiceModule::Mcp, &name)
        .await
        .unwrap();
    register(&a, &name, 333).await;
    a.reap_stale(&LivePids::of([333])).await.unwrap();
    assert!(
        a.find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_some()
    );
    assert!(
        b.find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_some(),
        "a's stale sweep must not reap b's pid-less running row"
    );
    assert_eq!(b.reap_stale(&LivePids::none()).await.unwrap().total(), 1);
}

#[tokio::test]
async fn status_and_count_are_per_instance() {
    let (a, b, _pg) = two_repos().await;
    let name = ServiceName::new(unique_name("svc"));
    register(&a, &name, 111).await;
    register(&b, &name, 222).await;

    a.update_service_stopped(ServiceModule::Mcp, &name)
        .await
        .unwrap();
    assert_eq!(
        a.count_running_services(ServiceModule::Mcp).await.unwrap(),
        0
    );
    assert_eq!(
        b.count_running_services(ServiceModule::Mcp).await.unwrap(),
        1
    );
    assert_eq!(
        b.find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .unwrap()
            .status,
        ServiceStatus::Running
    );
}

#[tokio::test]
async fn heartbeat_touches_own_rows_and_reaper_crosses_instances() {
    let (a, b, pg) = two_repos().await;
    let name = ServiceName::new(unique_name("svc"));
    register(&a, &name, 111).await;
    register(&b, &name, 222).await;

    age_heartbeat(&pg, a.instance_id(), 600).await;
    age_heartbeat(&pg, b.instance_id(), 600).await;
    assert_eq!(a.touch_heartbeat().await.unwrap(), 1);

    let reaped = b.delete_dead_instances(90).await.unwrap();
    assert!(reaped >= 1);
    assert!(
        a.find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_some(),
        "a heartbeated, so its row survives"
    );
    assert!(
        b.find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_none(),
        "b stopped heartbeating, so any instance may reap it"
    );
}

#[tokio::test]
async fn reaper_skips_an_instance_that_holds_its_claim() {
    let db = test_pool().await;
    let pg = (*db.write_pool()).clone();
    let claimed = ServiceRepository::new(&db, InstanceId::new(unique_name("alive")));
    let reaper = ServiceRepository::new(&db, InstanceId::new(unique_name("reaper")));
    let name = ServiceName::new(unique_name("svc"));

    let claim = claimed.claim_instance().await.expect("claim");
    register(&claimed, &name, 444).await;
    age_heartbeat(&pg, claimed.instance_id(), 600).await;

    reaper.delete_dead_instances(300).await.expect("reap");
    assert!(
        claimed
            .find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_some(),
        "a claimed replica with a stalled heartbeat must not be reaped"
    );

    claim.release().await;
    reaper.delete_dead_instances(300).await.expect("reap");
    assert!(
        claimed
            .find_service_by_name(ServiceModule::Mcp, &name)
            .await
            .unwrap()
            .is_none(),
        "an unclaimed replica with a stale heartbeat is reaped"
    );
}

#[tokio::test]
async fn fleet_count_spans_live_instances_and_counts_each_name_once() {
    let (a, b, pg) = two_repos().await;
    let shared = ServiceName::new(unique_name("svc"));
    let only_b = ServiceName::new(unique_name("svc"));
    a.touch_presence(NodeRole::All).await.expect("presence a");
    b.touch_presence(NodeRole::All).await.expect("presence b");
    register(&a, &shared, 111).await;
    register(&b, &shared, 222).await;
    register(&b, &only_b, 333).await;

    assert_eq!(
        a.count_running_services(ServiceModule::Mcp).await.unwrap(),
        1
    );
    let with_both = a
        .count_running_services_fleet(ServiceModule::Mcp)
        .await
        .unwrap();
    assert!(
        with_both >= 2,
        "both names run on live instances; the shared name counts once"
    );

    sqlx::query(
        "UPDATE instance_presence SET heartbeat_at = CURRENT_TIMESTAMP - make_interval(days => 1) \
         WHERE instance_id = $1",
    )
    .bind(b.instance_id().as_str())
    .execute(&pg)
    .await
    .expect("age presence");
    let without_b = a
        .count_running_services_fleet(ServiceModule::Mcp)
        .await
        .unwrap();
    assert!(
        without_b < with_both,
        "a name running only on a dead instance leaves the fleet count"
    );
}
