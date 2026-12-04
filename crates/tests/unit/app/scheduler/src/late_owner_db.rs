//! A configured job whose owner does not exist at boot is registered anyway,
//! skips its ticks while the owner is absent and is reported as waiting for
//! it; once a user of that name is created the job runs on a later tick with
//! no restart and leaves the waiting set. Joins the serialized
//! `scheduler-jobs-db` nextest group. Tests fail when `DATABASE_URL` is unset.

use std::sync::Arc;
use std::time::{Duration, Instant};

use systemprompt_identifiers::JobName;
use systemprompt_manifest::services::UnlistedJobs;
use systemprompt_scheduler::{JobConfig, SchedulerConfig, SchedulerRepository, SchedulerService};
use systemprompt_test_fixtures::{test_database_url, test_db_pool};

use crate::test_jobs::WORKING_JOB;

async fn run_count(repo: &SchedulerRepository, job: &JobName) -> i32 {
    repo.find_job(job)
        .await
        .expect("find_job")
        .expect("a waiting job is registered and has its row")
        .run_count
}

#[tokio::test]
async fn a_job_whose_owner_is_created_after_boot_runs_without_a_restart() {
    let url = test_database_url();
    let pool = test_db_pool().await;
    let (app_ctx, schedule) = crate::test_extension::scheduled_app(&url).await;
    let pg = pool.write_pool();

    let suffix = uuid::Uuid::new_v4().simple().to_string();
    let owner_name = format!("sp_late_owner_{suffix}");
    let owner_id = format!("sp-late-owner-id-{suffix}");
    let job = JobName::new(WORKING_JOB);

    let config = SchedulerConfig {
        enabled: true,
        jobs: vec![
            JobConfig::new(job.clone())
                .with_owner(owner_name.as_str())
                .with_schedule("* * * * * *"),
        ],
        bootstrap_jobs: Vec::new(),
        distributed_lock: false,
        unlisted_jobs: UnlistedJobs::Warn,
    };
    let startup = SchedulerService::new(config, &pool, app_ctx, Arc::clone(&schedule))
        .expect("scheduler")
        .start()
        .await
        .expect("a missing owner does not refuse the start");
    let handle = startup.handle.expect("enabled scheduler yields a handle");
    assert!(startup.degraded.is_empty(), "{:?}", startup.degraded);
    let waits = startup.owner_waits;
    assert!(waits.is_waiting(&job), "the job waits for its owner");
    assert_eq!(waits.waiting()[0].owner, owner_name);

    let repo = SchedulerRepository::new(&pool);
    let before = run_count(&repo, &job).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        run_count(&repo, &job).await,
        before,
        "ticks are skipped while the owner is absent"
    );
    assert!(waits.is_waiting(&job));

    let email = format!("{owner_name}@test.invalid");
    sqlx::query("INSERT INTO users (id, name, email, status) VALUES ($1, $2, $3, 'active')")
        .bind(&owner_id)
        .bind(&owner_name)
        .bind(&email)
        .execute(&*pg)
        .await
        .expect("create the owner after boot");

    let deadline = Instant::now() + Duration::from_secs(10);
    while run_count(&repo, &job).await == before {
        assert!(
            Instant::now() < deadline,
            "the job never ran after its owner was created"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(
        !waits.is_waiting(&job),
        "a resolved owner leaves the waiting set"
    );

    handle.shutdown().await.expect("shutdown");
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(&owner_id)
        .execute(&*pg)
        .await
        .expect("remove the owner");
}
