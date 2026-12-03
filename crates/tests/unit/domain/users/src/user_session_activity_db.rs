//! The user activity projection: each user's row is stamped by session
//! inserts and activity bumps past the minute, queued by a delete or a move
//! to another user, and recounted by its refresh. Every test writes sessions
//! into hours no other test writes.

use chrono::{DateTime, Duration, TimeZone, Utc};
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};
use uuid::Uuid;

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

async fn activity(pool: &sqlx::PgPool, user_id: &str) -> Option<DateTime<Utc>> {
    sqlx::query_scalar("SELECT last_activity_at FROM user_session_activity WHERE user_id = $1")
        .bind(user_id)
        .fetch_optional(pool)
        .await
        .expect("activity row")
}

async fn queued_activity(pool: &sqlx::PgPool, user_id: &str) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM projection_backlog \
         WHERE projection = 'user_session_activity' AND key = $1)",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("queued activity")
}

async fn refresh_activity(pool: &sqlx::PgPool, user_ids: &[String]) {
    sqlx::query("SELECT refresh_user_session_activity($1)")
        .bind(user_ids)
        .execute(pool)
        .await
        .expect("refresh activity");
    sqlx::query("DELETE FROM projection_backlog WHERE projection = 'user_session_activity' AND key = ANY($1)")
        .bind(user_ids)
        .execute(pool)
        .await
        .expect("clear queued activity");
}

async fn cleanup(pool: &sqlx::PgPool, ids: &[String]) {
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(ids)
        .execute(pool)
        .await
        .ok();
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
    assert!(
        queued_activity(pool, &user).await,
        "a delete queues its user"
    );
    refresh_activity(pool, std::slice::from_ref(&user)).await;
    assert_eq!(
        activity(pool, &user).await,
        Some(hour + Duration::minutes(5)),
        "the refresh recounts from the sessions left"
    );

    sqlx::query("UPDATE user_sessions SET user_id = $2 WHERE session_id = $1")
        .bind(&early)
        .bind(&other)
        .execute(pool)
        .await
        .expect("move the session to another user");
    assert!(
        queued_activity(pool, &user).await,
        "a move queues the user it left"
    );
    refresh_activity(pool, std::slice::from_ref(&user)).await;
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
    refresh_activity(pool, std::slice::from_ref(&other)).await;
    assert_eq!(
        activity(pool, &other).await,
        Some(hour + Duration::minutes(5)),
        "the refresh restores the row"
    );

    cleanup(pool, &[user.clone(), other.clone()]).await;
    assert_eq!(
        activity(pool, &other).await,
        None,
        "the row goes with its user"
    );
}
