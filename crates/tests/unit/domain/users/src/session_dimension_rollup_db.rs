//! The session dimension rollup and the user activity table are kept by
//! triggers: after each insert, reclassification, move, delete and user
//! status change, the rollup's rows for the touched hours equal a recount of
//! those hours, and each user's activity row matches its sessions. Every test
//! writes sessions into hours no other test writes.

use chrono::{DateTime, Duration, TimeZone, Utc};
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};
use uuid::Uuid;

const ROLLUP_ROWS: &str = "SELECT dimension, dimension_key, SUM(sessions)::bigint \
     FROM session_dimension_rollup_hourly WHERE bucket >= $1 AND bucket < $2 \
     GROUP BY 1, 2 HAVING SUM(sessions) <> 0 ORDER BY 1, 2";

const DIRECT_ROWS: &str = "SELECT k.dimension, k.dimension_key, COUNT(*)::bigint \
     FROM user_sessions s \
     CROSS JOIN LATERAL session_dimension_keys(s.referrer_source, s.country, s.device_type) k \
     WHERE s.started_at >= $1 AND s.started_at < $2 \
       AND session_is_counted_visit(s.is_bot, s.is_ai_crawler, s.is_scanner, s.is_behavioral_bot, s.request_count) \
       AND NOT EXISTS (SELECT 1 FROM users d WHERE d.id = s.user_id AND d.status = 'deleted') \
     GROUP BY 1, 2 ORDER BY 1, 2";

fn isolated_hour() -> DateTime<Utc> {
    let offset = i64::try_from(Uuid::new_v4().as_u128() % 200_000).unwrap_or(0);
    Utc.with_ymd_and_hms(1960, 1, 1, 0, 0, 0)
        .single()
        .expect("epoch")
        + Duration::hours(offset * 4)
}

async fn seed_user(pool: &sqlx::PgPool) -> String {
    let id = format!("user-rollup-{}", Uuid::new_v4());
    sqlx::query("INSERT INTO users (id, name, email) VALUES ($1, $1, $2)")
        .bind(&id)
        .bind(format!("{id}@example.test"))
        .execute(pool)
        .await
        .expect("seed user");
    id
}

async fn seed_session(
    pool: &sqlx::PgPool,
    user_id: &str,
    started_at: DateTime<Utc>,
    country: &str,
    request_count: i32,
) -> String {
    let id = format!("sess-rollup-{}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO user_sessions (session_id, user_id, started_at, last_activity_at, country, \
         device_type, referrer_source, request_count) VALUES ($1, $2, $3, $3, $4, 'mobile', \
         'search', $5)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(started_at)
    .bind(country)
    .bind(request_count)
    .execute(pool)
    .await
    .expect("seed session");
    id
}

async fn assert_rollup_matches(pool: &sqlx::PgPool, hour: DateTime<Utc>, step: &str) {
    let to = hour + Duration::hours(4);
    let rollup: Vec<(String, String, i64)> = sqlx::query_as(ROLLUP_ROWS)
        .bind(hour)
        .bind(to)
        .fetch_all(pool)
        .await
        .expect("rollup rows");
    let direct: Vec<(String, String, i64)> = sqlx::query_as(DIRECT_ROWS)
        .bind(hour)
        .bind(to)
        .fetch_all(pool)
        .await
        .expect("direct rows");
    assert_eq!(rollup, direct, "rollup equals a recount after {step}");
}

async fn activity(pool: &sqlx::PgPool, user_id: &str) -> Option<DateTime<Utc>> {
    sqlx::query_scalar("SELECT last_activity_at FROM user_session_activity WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .expect("activity row")
}

async fn cleanup(pool: &sqlx::PgPool, ids: &[String]) {
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(ids)
        .execute(pool)
        .await
        .ok();
}

#[tokio::test]
async fn rollup_follows_session_writes() {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let write = db.write_pool();
    let pool: &sqlx::PgPool = &write;
    let hour = isolated_hour();
    let user = seed_user(pool).await;

    let counted = seed_session(pool, &user, hour, "DE", 1).await;
    let idle = seed_session(pool, &user, hour + Duration::minutes(10), "GB", 0).await;
    let moved = seed_session(pool, &user, hour + Duration::hours(1), "US", 2).await;
    assert_rollup_matches(pool, hour, "insert").await;

    sqlx::query("UPDATE user_sessions SET request_count = 1 WHERE session_id = $1")
        .bind(&idle)
        .execute(pool)
        .await
        .expect("idle session makes a request");
    assert_rollup_matches(pool, hour, "a session entering membership").await;

    sqlx::query("UPDATE user_sessions SET is_scanner = true WHERE session_id = $1")
        .bind(&counted)
        .execute(pool)
        .await
        .expect("reclassify");
    assert_rollup_matches(pool, hour, "reclassification").await;

    sqlx::query(
        "UPDATE user_sessions SET country = 'FR', started_at = started_at + INTERVAL '1 hour' \
         WHERE session_id = $1",
    )
    .bind(&moved)
    .execute(pool)
    .await
    .expect("move key and bucket");
    assert_rollup_matches(pool, hour, "a key and bucket change").await;

    sqlx::query("DELETE FROM user_sessions WHERE session_id = $1")
        .bind(&idle)
        .execute(pool)
        .await
        .expect("delete");
    assert_rollup_matches(pool, hour, "delete").await;

    cleanup(pool, std::slice::from_ref(&user)).await;
    assert_rollup_matches(pool, hour, "user removal").await;
}

#[tokio::test]
async fn rollup_follows_user_status_and_hard_delete() {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let write = db.write_pool();
    let pool: &sqlx::PgPool = &write;
    let hour = isolated_hour();
    let kept = seed_user(pool).await;
    let removed = seed_user(pool).await;
    seed_session(pool, &kept, hour, "DE", 1).await;
    seed_session(pool, &removed, hour, "DE", 3).await;
    seed_session(pool, &removed, hour + Duration::hours(2), "", 1).await;
    assert_rollup_matches(pool, hour, "insert").await;

    for status in ["deleted", "active", "deleted"] {
        sqlx::query("UPDATE users SET status = $2 WHERE id = $1")
            .bind(&removed)
            .bind(status)
            .execute(pool)
            .await
            .expect("status change");
        assert_rollup_matches(pool, hour, status).await;
    }

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(&removed)
        .execute(pool)
        .await
        .expect("hard delete of a deleted user");
    assert_rollup_matches(pool, hour, "hard delete of a deleted user").await;

    sqlx::query("SELECT session_dimension_rollup_recount($1, $2)")
        .bind(hour)
        .bind(hour + Duration::hours(4))
        .execute(pool)
        .await
        .expect("recount");
    assert_rollup_matches(pool, hour, "recount").await;

    cleanup(pool, &[kept]).await;
}

#[tokio::test]
async fn activity_advances_by_the_minute_and_forgets_what_left() {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let write = db.write_pool();
    let pool: &sqlx::PgPool = &write;
    let hour = isolated_hour();
    let user = seed_user(pool).await;
    let other = seed_user(pool).await;
    assert_eq!(activity(pool, &user).await, None, "no session, no row");

    let early = seed_session(pool, &user, hour, "DE", 1).await;
    assert_eq!(activity(pool, &user).await, Some(hour), "insert records");

    let bump = |at: DateTime<Utc>, id: String| async move {
        sqlx::query("UPDATE user_sessions SET last_activity_at = $2 WHERE session_id = $1")
            .bind(id)
            .bind(at)
            .execute(pool)
            .await
            .expect("activity bump");
    };
    bump(hour + Duration::seconds(30), early.clone()).await;
    assert_eq!(
        activity(pool, &user).await,
        Some(hour),
        "a bump within the minute writes nothing"
    );
    bump(hour + Duration::minutes(5), early.clone()).await;
    assert_eq!(
        activity(pool, &user).await,
        Some(hour + Duration::minutes(5)),
        "a bump past the minute advances"
    );

    let late = seed_session(pool, &user, hour + Duration::hours(1), "DE", 1).await;
    assert_eq!(activity(pool, &user).await, Some(hour + Duration::hours(1)));

    sqlx::query("DELETE FROM user_sessions WHERE session_id = $1")
        .bind(&late)
        .execute(pool)
        .await
        .expect("delete the latest session");
    assert_eq!(
        activity(pool, &user).await,
        Some(hour + Duration::minutes(5)),
        "a delete recounts from the sessions left"
    );

    sqlx::query("UPDATE user_sessions SET user_id = $2 WHERE session_id = $1")
        .bind(&early)
        .bind(&other)
        .execute(pool)
        .await
        .expect("move the session to another user");
    assert_eq!(
        activity(pool, &user).await,
        None,
        "a user left with no session has no row"
    );
    assert_eq!(
        activity(pool, &other).await,
        Some(hour + Duration::minutes(5))
    );

    sqlx::query("DELETE FROM user_session_activity WHERE user_id = $1")
        .bind(&other)
        .execute(pool)
        .await
        .expect("drop the row");
    let next: Option<String> = sqlx::query_scalar(
        "SELECT user_session_activity_recount(\
         COALESCE((SELECT max(id) FROM users WHERE id < $1), ''), 1)",
    )
    .bind(&other)
    .fetch_one(pool)
    .await
    .expect("recount");
    assert_eq!(
        next.as_deref(),
        Some(other.as_str()),
        "the recount takes the next key"
    );
    assert_eq!(
        activity(pool, &other).await,
        Some(hour + Duration::minutes(5)),
        "the recount restores the row"
    );

    cleanup(pool, &[user.clone(), other.clone()]).await;
    assert_eq!(
        activity(pool, &other).await,
        None,
        "the row goes with its user"
    );
}
