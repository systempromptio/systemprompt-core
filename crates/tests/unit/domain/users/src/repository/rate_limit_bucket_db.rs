//! DB-backed tests for `UserRateLimitBucketRepository`: concurrent hits on
//! one key count exactly, and pruning removes only elapsed windows.

use chrono::{Duration, Utc};
use systemprompt_database::DbPool;
use systemprompt_identifiers::UserId;
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};
use systemprompt_users::{RateLimitHits, UserRateLimitBucketRepository};
use uuid::Uuid;

async fn repo() -> (UserRateLimitBucketRepository, DbPool) {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let repo = UserRateLimitBucketRepository::new(&db);
    (repo, db)
}

// `prune` is global by window, so a cutoff at or after "now" would wipe the
// live rows of every test sharing the database. Tests remove their own rows
// by user id instead and only ever prune windows that are days old.
async fn cleanup(db: &DbPool, user: &UserId) {
    let pg = db.write_pool();
    sqlx::query("DELETE FROM user_rate_limit_buckets WHERE user_id = $1")
        .bind(user.as_str())
        .execute(&*pg)
        .await
        .expect("cleanup buckets");
}

async fn hit(
    repo: &UserRateLimitBucketRepository,
    user: &UserId,
    scope: &str,
    window: chrono::DateTime<Utc>,
) -> systemprompt_users::Result<i64> {
    let totals = repo
        .add_hits(&[RateLimitHits {
            user_id: user.clone(),
            scope: scope.to_owned(),
            window_start: window,
            hits: 1,
        }])
        .await?;
    Ok(totals.first().map_or(0, |total| total.hits))
}

fn user() -> UserId {
    UserId::new(format!("rl-bucket-{}", Uuid::new_v4().simple()))
}

#[tokio::test]
async fn thirty_two_concurrent_hits_on_one_key_sum_to_exactly_thirty_two() {
    let (repo, db) = repo().await;
    let user = user();
    let window = Utc::now();

    let mut tasks = Vec::new();
    for _ in 0..32 {
        let repo = repo.clone();
        let user = user.clone();
        tasks.push(tokio::spawn(async move {
            hit(&repo, &user, "test", window).await.expect("hit")
        }));
    }
    let mut seen = Vec::new();
    for task in tasks {
        seen.push(task.await.expect("join"));
    }
    seen.sort_unstable();

    assert_eq!(
        seen,
        (1..=32).collect::<Vec<i64>>(),
        "every hit must observe a distinct count; a lost update would repeat one"
    );
    let next = hit(&repo, &user, "test", window).await.expect("hit");
    assert_eq!(next, 33);

    cleanup(&db, &user).await;
}

#[tokio::test]
async fn scopes_and_windows_count_independently() {
    let (repo, db) = repo().await;
    let user = user();
    let window = Utc::now();
    let later = window + Duration::seconds(10);

    hit(&repo, &user, "a", window).await.expect("hit");
    hit(&repo, &user, "a", window).await.expect("hit");
    let other_scope = hit(&repo, &user, "b", window).await.expect("hit");
    let other_window = hit(&repo, &user, "a", later).await.expect("hit");

    assert_eq!(other_scope, 1, "a different scope starts its own counter");
    assert_eq!(other_window, 1, "a later window starts its own counter");

    cleanup(&db, &user).await;
}

#[tokio::test]
async fn prune_removes_only_windows_before_the_cutoff() {
    let (repo, db) = repo().await;
    let user = user();
    let old = Utc::now() - Duration::days(400);
    let recent = Utc::now();

    hit(&repo, &user, "prune", old).await.expect("hit");
    hit(&repo, &user, "prune", recent).await.expect("hit");

    let removed = repo.prune(old + Duration::seconds(1)).await.expect("prune");
    assert!(removed >= 1, "the elapsed window must be removed");

    let survivor = hit(&repo, &user, "prune", recent).await.expect("hit");
    assert_eq!(survivor, 2, "the current window keeps its count");
    let revived = hit(&repo, &user, "prune", old).await.expect("hit");
    assert_eq!(revived, 1, "the pruned window restarts from zero");

    cleanup(&db, &user).await;
}

#[tokio::test]
async fn one_batch_adds_each_delta_and_returns_every_total() {
    let (repo, db) = repo().await;
    let user = user();
    let window = Utc::now();
    hit(&repo, &user, "batch-a", window).await.expect("seed");

    let totals = repo
        .add_hits(&[
            RateLimitHits {
                user_id: user.clone(),
                scope: "batch-a".to_owned(),
                window_start: window,
                hits: 4,
            },
            RateLimitHits {
                user_id: user.clone(),
                scope: "batch-b".to_owned(),
                window_start: window,
                hits: 3,
            },
        ])
        .await
        .expect("batch");

    let total = |scope: &str| {
        totals
            .iter()
            .find(|t| t.scope == scope)
            .map(|t| t.hits)
            .expect("a total per delta")
    };
    assert_eq!(
        total("batch-a"),
        5,
        "a delta adds to the bucket's existing hits"
    );
    assert_eq!(total("batch-b"), 3, "a delta on a new bucket starts it");
    assert!(repo.add_hits(&[]).await.expect("empty").is_empty());
    cleanup(&db, &user).await;
}
