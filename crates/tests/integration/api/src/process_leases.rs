//! Two `worker` replicas sharing one database split the supervised processes
//! by rendezvous hashing, a crashed worker's processes move to the survivor,
//! and the proxy's owner lookup resolves each process to its lease holder. A
//! withdrawn presence and an announced lease release each reach a listener on
//! the process ownership channel, which is what wakes a peer's lease loop.

use std::collections::BTreeMap;

use systemprompt_api::services::server::lifecycle::process_ownership::{
    KeyAction, LEASE_TTL, OwnershipStep, ProcessKey, key_action, ownership_step,
};
use systemprompt_database::{
    CoordinationRepositories, CreateServiceInput, DbPool, PROCESS_OWNERSHIP_CHANNEL,
    ProcessOwnershipWake, ServiceModule, ServiceRepository, ServiceStatus,
};
use systemprompt_identifiers::{InstanceId, ServiceName};
use systemprompt_manifest::profile::NodeRole;
use systemprompt_test_fixtures::test_db_pool;
use systemprompt_traits::LeaseRepository;

struct Worker {
    id: InstanceId,
    services: ServiceRepository,
    coordination: CoordinationRepositories,
}

impl Worker {
    async fn boot(db: &DbPool, url: &str) -> Self {
        let id = InstanceId::new(format!("worker_{}", uuid::Uuid::new_v4().simple()));
        let worker = Self {
            services: ServiceRepository::new(db, id.clone()),
            coordination: CoordinationRepositories::new(db, id.clone()),
            id,
        };
        worker
            .services
            .advertise_endpoint(url)
            .await
            .expect("advertise");
        worker
            .services
            .touch_presence(NodeRole::Worker)
            .await
            .expect("presence");
        worker
    }

    async fn reachable_peers(&self, cohort: &[&InstanceId]) -> Vec<InstanceId> {
        self.services
            .list_reachable_instances(NodeRole::Worker, LEASE_TTL.as_secs() as i64)
            .await
            .expect("reachable workers")
            .into_iter()
            .filter(|id| cohort.contains(&id))
            .collect()
    }

    async fn tick(&self, keys: &[ProcessKey], workers: &[InstanceId], held: &mut Vec<ProcessKey>) {
        for key in keys {
            let holds = held.contains(key);
            let lease = key.lease_key();
            match key_action(&lease, &self.id, workers, workers, holds) {
                KeyAction::Claim | KeyAction::Renew => {
                    let claim = self
                        .coordination
                        .leases
                        .claim(&lease, LEASE_TTL)
                        .await
                        .expect("claim");
                    match ownership_step(holds, claim.as_ref(), &self.id) {
                        OwnershipStep::Acquired => {
                            self.services
                                .create_service(CreateServiceInput {
                                    name: key.name(),
                                    module_name: ServiceModule::Mcp,
                                    status: ServiceStatus::Running,
                                    port: 5600,
                                    binary_mtime: None,
                                })
                                .await
                                .expect("register running row");
                            held.push(key.clone());
                        },
                        OwnershipStep::Lost => held.retain(|k| k != key),
                        OwnershipStep::Renewed | OwnershipStep::Standby => {},
                    }
                },
                KeyAction::HandOver => {
                    let held_lease = self
                        .coordination
                        .leases
                        .holder(&lease)
                        .await
                        .expect("holder")
                        .expect("a held lease has a holder row");
                    self.coordination
                        .leases
                        .release(&held_lease)
                        .await
                        .expect("release");
                    held.retain(|k| k != key);
                },
                KeyAction::Skip => {},
            }
        }
    }
}

async fn crash(db: &DbPool, id: &InstanceId) {
    let statements = [
        "UPDATE services SET heartbeat_at = CURRENT_TIMESTAMP - make_interval(days => 1) WHERE \
         instance_id = $1",
        "UPDATE instance_endpoints SET heartbeat_at = CURRENT_TIMESTAMP - make_interval(days => \
         1) WHERE instance_id = $1",
        "UPDATE instance_presence SET heartbeat_at = CURRENT_TIMESTAMP - make_interval(days => 1) \
         WHERE instance_id = $1",
    ];
    for statement in statements {
        sqlx::query(statement)
            .bind(id.as_str())
            .execute(&*db.write_pool())
            .await
            .expect("age heartbeat");
    }
}

#[tokio::test]
async fn two_workers_split_processes_and_the_survivor_takes_over_a_crashed_peer() {
    let db = test_db_pool().await;
    let a = Worker::boot(&db, "http://10.0.0.1:8080").await;
    let b = Worker::boot(&db, "http://10.0.0.2:8080").await;
    let api = ServiceRepository::new(
        &db,
        InstanceId::new(format!("api_{}", uuid::Uuid::new_v4().simple())),
    );
    let cohort = [&a.id, &b.id];
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let keys: Vec<ProcessKey> = (0..24)
        .map(|i| {
            ProcessKey::new(
                ServiceModule::Mcp,
                ServiceName::new(format!("svc{i}_{suffix}")),
            )
        })
        .collect();

    let workers = a.reachable_peers(&cohort).await;
    assert_eq!(workers.len(), 2, "both workers are reachable");
    let (mut held_a, mut held_b) = (Vec::new(), Vec::new());
    a.tick(&keys, &workers, &mut held_a).await;
    b.tick(&keys, &workers, &mut held_b).await;

    assert!(
        !held_a.is_empty() && !held_b.is_empty(),
        "the processes are split"
    );
    assert_eq!(
        held_a.len() + held_b.len(),
        keys.len(),
        "every process has one owner"
    );
    assert!(
        held_a.iter().all(|key| !held_b.contains(key)),
        "no process has two owners"
    );

    let expected: BTreeMap<&ServiceName, &InstanceId> = held_a
        .iter()
        .map(|key| (key.name(), &a.id))
        .chain(held_b.iter().map(|key| (key.name(), &b.id)))
        .collect();
    for (name, holder) in &expected {
        let owner = api
            .find_process_owner(ServiceModule::Mcp, name)
            .await
            .expect("lookup")
            .expect("owner found");
        assert_eq!(
            &&owner.instance_id, holder,
            "{name} resolves to its lease holder"
        );
    }

    crash(&db, &b.id).await;
    let survivors = a.reachable_peers(&cohort).await;
    assert_eq!(
        survivors,
        vec![a.id.clone()],
        "the crashed worker is unreachable"
    );
    a.tick(&keys, &survivors, &mut held_a).await;
    assert_eq!(held_a.len(), keys.len(), "the survivor owns every process");
    for key in &keys {
        let owner = api
            .find_process_owner(ServiceModule::Mcp, key.name())
            .await
            .expect("lookup")
            .expect("owner found");
        assert_eq!(
            owner.instance_id,
            a.id,
            "{} moved to the survivor",
            key.name()
        );
    }
}

#[tokio::test]
async fn a_gracefully_departing_worker_hands_its_processes_over_within_one_tick() {
    let db = test_db_pool().await;
    let leaving = Worker::boot(&db, "http://10.0.1.1:8080").await;
    let staying = Worker::boot(&db, "http://10.0.1.2:8080").await;
    let cohort = [&leaving.id, &staying.id];
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let keys: Vec<ProcessKey> = (0..24)
        .map(|i| {
            ProcessKey::new(
                ServiceModule::Mcp,
                ServiceName::new(format!("dep{i}_{suffix}")),
            )
        })
        .collect();

    let workers = leaving.reachable_peers(&cohort).await;
    let (mut held_leaving, mut held_staying) = (Vec::new(), Vec::new());
    leaving.tick(&keys, &workers, &mut held_leaving).await;
    staying.tick(&keys, &workers, &mut held_staying).await;
    assert!(
        !held_leaving.is_empty(),
        "the leaving worker holds processes"
    );

    leaving
        .services
        .delete_presence()
        .await
        .expect("withdraw presence");
    let survivors = staying.reachable_peers(&cohort).await;
    assert_eq!(
        survivors,
        vec![staying.id.clone()],
        "a withdrawn worker leaves the reachable set at once, not after the lease TTL"
    );

    staying.tick(&keys, &survivors, &mut held_staying).await;
    assert!(
        held_leaving.iter().all(|key| !held_staying.contains(key)),
        "a lease still held by the departing worker is not taken: no process has two owners"
    );

    for key in held_leaving.drain(..) {
        let lease = leaving
            .coordination
            .leases
            .holder(&key.lease_key())
            .await
            .expect("holder")
            .expect("a held lease has a holder row");
        leaving
            .coordination
            .leases
            .release(&lease)
            .await
            .expect("release after stop");
    }
    staying.tick(&keys, &survivors, &mut held_staying).await;
    assert_eq!(
        held_staying.len(),
        keys.len(),
        "the survivor claims every released process on its next tick"
    );
}

async fn ownership_listener(db: &DbPool) -> sqlx::postgres::PgListener {
    let mut listener = sqlx::postgres::PgListener::connect_with(&db.session_pool())
        .await
        .expect("listener");
    listener
        .listen(PROCESS_OWNERSHIP_CHANNEL)
        .await
        .expect("listen");
    listener
}

async fn hears(listener: &mut sqlx::postgres::PgListener, payload: &str) -> bool {
    let wanted = async {
        loop {
            match listener.recv().await {
                Ok(notification) if notification.payload() == payload => return true,
                Ok(_) => {},
                Err(_) => return false,
            }
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), wanted)
        .await
        .unwrap_or(false)
}

#[tokio::test]
async fn a_withdrawn_presence_and_a_released_lease_are_announced_to_listeners() {
    let db = test_db_pool().await;
    let leaving = Worker::boot(&db, "http://10.0.2.1:8080").await;
    let key = ProcessKey::new(
        ServiceModule::Mcp,
        ServiceName::new(format!("wake_{}", uuid::Uuid::new_v4().simple())),
    );
    let mut listener = ownership_listener(&db).await;

    assert_eq!(
        leaving
            .services
            .delete_presence()
            .await
            .expect("withdraw presence"),
        1
    );
    assert!(
        hears(&mut listener, leaving.id.as_str()).await,
        "the withdrawal names the departing worker on the ownership channel"
    );

    let lease = key.lease_key();
    leaving
        .services
        .announce_process_released(&lease)
        .await
        .expect("announce release");
    assert!(
        hears(&mut listener, lease.as_str()).await,
        "the release names the lease on the ownership channel"
    );
}

#[tokio::test]
async fn a_lease_loop_waiting_on_the_wake_returns_when_a_peer_withdraws() {
    let db = test_db_pool().await;
    let leaving = Worker::boot(&db, "http://10.0.3.1:8080").await;
    db.bind_notifications(&systemprompt_traits::BackgroundTasks::default());
    let mut wake = ProcessOwnershipWake::new(&db);
    assert!(
        wake.wait(std::time::Duration::from_secs(10)).await,
        "a hub session that has just connected reports a wake"
    );
    assert!(wake.is_listening());

    let long = std::time::Duration::from_secs(30);
    let started = std::time::Instant::now();
    let (woken, withdrawn) = tokio::join!(wake.wait(long), leaving.services.delete_presence());
    withdrawn.expect("withdraw presence");
    assert!(woken, "the wait ends on the announcement");
    assert!(
        started.elapsed() < long,
        "the wait ends before its timeout: {:?}",
        started.elapsed()
    );
}
