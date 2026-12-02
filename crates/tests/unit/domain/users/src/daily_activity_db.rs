//! `UserRepository::list_signups_per_day` counts person accounts created per
//! UTC day, leaving out service, temporary, deleted and bot accounts, and
//! `list_logins_per_day` counts registered sessions started per day with
//! their distinct users. Rows are seeded on a day no other test writes.

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};
use systemprompt_users::{DailyLogins, DailySignups, UserRepository};
use uuid::Uuid;

fn isolated_day() -> DateTime<Utc> {
    let offset = i64::try_from(Uuid::new_v4().as_u128() % 4000).unwrap_or(0);
    Utc.with_ymd_and_hms(1980, 1, 1, 0, 0, 0)
        .single()
        .expect("epoch")
        + Duration::days(offset)
}

async fn seed_user(
    pool: &sqlx::PgPool,
    created_at: DateTime<Utc>,
    status: &str,
    account_kind: &str,
    is_bot: bool,
) -> String {
    let id = format!("user-daily-{}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO users (id, name, email, status, account_kind, is_bot, created_at) \
         VALUES ($1, $1, $2, $3, $4, $5, $6)",
    )
    .bind(&id)
    .bind(format!("{id}@example.test"))
    .bind(status)
    .bind(account_kind)
    .bind(is_bot)
    .bind(created_at)
    .execute(pool)
    .await
    .expect("seed user");
    id
}

async fn seed_session(
    pool: &sqlx::PgPool,
    user_id: Option<&str>,
    user_type: &str,
    started_at: DateTime<Utc>,
) {
    sqlx::query(
        "INSERT INTO user_sessions (session_id, user_id, user_type, started_at) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(format!("sess-daily-{}", Uuid::new_v4()))
    .bind(user_id)
    .bind(user_type)
    .bind(started_at)
    .execute(pool)
    .await
    .expect("seed session");
}

async fn cleanup(pool: &sqlx::PgPool, ids: &[String]) {
    sqlx::query("DELETE FROM user_sessions WHERE user_id = ANY($1)")
        .bind(ids)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(ids)
        .execute(pool)
        .await
        .ok();
}

#[tokio::test]
async fn signups_and_logins_are_counted_per_day() {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let pool = db.write_pool();
    let day = isolated_day();
    let next = day + Duration::days(1);

    let first = seed_user(&pool, day + Duration::hours(1), "active", "person", false).await;
    let second = seed_user(&pool, day + Duration::hours(2), "pending", "person", false).await;
    let third = seed_user(&pool, next + Duration::hours(3), "active", "person", false).await;
    let ignored = vec![
        seed_user(&pool, day, "active", "service", false).await,
        seed_user(&pool, day, "temporary", "person", false).await,
        seed_user(&pool, day, "active", "person", true).await,
    ];

    seed_session(&pool, Some(&first), "registered", day + Duration::hours(4)).await;
    seed_session(&pool, Some(&first), "registered", day + Duration::hours(5)).await;
    seed_session(&pool, Some(&second), "registered", day + Duration::hours(6)).await;
    seed_session(&pool, Some(&third), "anon", day + Duration::hours(7)).await;
    seed_session(&pool, Some(&third), "registered", next + Duration::hours(8)).await;

    let repo = UserRepository::new(&db);
    let until = next + Duration::days(1);
    let signups = repo.list_signups_per_day(day, until).await;
    let logins = repo.list_logins_per_day(day, until).await;

    let mut ids = vec![first, second, third];
    ids.extend(ignored);
    cleanup(&pool, &ids).await;

    let d0: NaiveDate = day.date_naive();
    let d1: NaiveDate = next.date_naive();
    assert_eq!(
        signups.expect("signups"),
        vec![
            DailySignups {
                day: d0,
                signups: 2
            },
            DailySignups {
                day: d1,
                signups: 1
            },
        ]
    );
    assert_eq!(
        logins.expect("logins"),
        vec![
            DailyLogins {
                day: d0,
                logins: 3,
                unique_users: 2
            },
            DailyLogins {
                day: d1,
                logins: 1,
                unique_users: 1
            },
        ]
    );
}
