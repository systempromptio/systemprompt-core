//! The session dimension rollup: after each insert, reclassification, move,
//! delete and user status change, the rollup's rows for the touched hours
//! equal a recount of those hours, and a queued hour is rebuilt whole by its
//! refresh. Every test writes sessions into hours no other test writes.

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

async fn refresh_hours(pool: &sqlx::PgPool, hour: DateTime<Utc>) {
    sqlx::query(
        "SELECT refresh_session_dimension_rollup_hourly(ARRAY(\
         SELECT to_char(h AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24\":00:00Z\"') \
         FROM generate_series($1::timestamptz, $2::timestamptz, INTERVAL '1 hour') h))",
    )
    .bind(hour)
    .bind(hour + Duration::hours(3))
    .execute(pool)
    .await
    .expect("refresh hours");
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

    refresh_hours(pool, hour).await;
    assert_rollup_matches(pool, hour, "refresh").await;

    sqlx::query("DELETE FROM session_dimension_rollup_hourly WHERE bucket >= $1 AND bucket < $2")
        .bind(hour)
        .bind(hour + Duration::hours(4))
        .execute(pool)
        .await
        .expect("drop the hours, as an upgrade finds them");
    refresh_hours(pool, hour).await;
    assert_rollup_matches(pool, hour, "a queued hour rebuilt from the ledger").await;

    cleanup(pool, &[kept]).await;
}
