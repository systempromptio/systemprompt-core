//! `OverviewAnalyticsRepository::list_daily_traffic` counts human sessions
//! with a request per UTC day, their distinct visitors (fingerprint, else
//! session), the sessions with at most one engagement event, and the
//! engagement page views. Rows are seeded on a day no other test writes.

use chrono::{DateTime, Duration, TimeZone, Utc};
use systemprompt_analytics::{DailyTraffic, OverviewAnalyticsRepository};
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};
use uuid::Uuid;

fn isolated_day() -> DateTime<Utc> {
    let offset = i64::try_from(Uuid::new_v4().as_u128() % 4000).unwrap_or(0);
    Utc.with_ymd_and_hms(1970, 1, 2, 0, 0, 0)
        .single()
        .expect("epoch")
        + Duration::days(offset)
}

async fn seed_session(
    pool: &sqlx::PgPool,
    started_at: DateTime<Utc>,
    fingerprint: Option<&str>,
    request_count: i32,
    is_bot: bool,
    page_views: usize,
) -> String {
    let session_id = format!("sess-daily-traffic-{}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO user_sessions (session_id, started_at, fingerprint_hash, request_count, is_bot) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(&session_id)
    .bind(started_at)
    .bind(fingerprint)
    .bind(request_count)
    .bind(is_bot)
    .execute(pool)
    .await
    .expect("seed session");
    for _ in 0..page_views {
        sqlx::query(
            "INSERT INTO engagement_events (session_id, user_id, page_url) VALUES ($1, 'anon', '/')",
        )
        .bind(&session_id)
        .execute(pool)
        .await
        .expect("seed engagement");
    }
    session_id
}

#[tokio::test]
async fn daily_traffic_counts_visitors_bounces_and_page_views() {
    ensure_test_bootstrap();
    let db = test_db_pool().await;
    let pool = db.write_pool();
    let day = isolated_day();
    let fingerprint = format!("fp-daily-{}", Uuid::new_v4());

    let ids = vec![
        seed_session(
            &pool,
            day + Duration::hours(1),
            Some(&fingerprint),
            3,
            false,
            3,
        )
        .await,
        seed_session(
            &pool,
            day + Duration::hours(2),
            Some(&fingerprint),
            1,
            false,
            1,
        )
        .await,
        seed_session(&pool, day + Duration::hours(3), None, 1, false, 0).await,
        seed_session(&pool, day + Duration::hours(4), None, 0, false, 2).await,
        seed_session(&pool, day + Duration::hours(5), None, 4, true, 5).await,
        seed_session(&pool, day + Duration::days(1), None, 2, false, 2).await,
    ];

    let rows = OverviewAnalyticsRepository::new(&db)
        .list_daily_traffic(day, day + Duration::days(2))
        .await;

    sqlx::query("DELETE FROM engagement_events WHERE session_id = ANY($1)")
        .bind(&ids)
        .execute(&*pool)
        .await
        .ok();
    sqlx::query("DELETE FROM user_sessions WHERE session_id = ANY($1)")
        .bind(&ids)
        .execute(&*pool)
        .await
        .ok();

    assert_eq!(
        rows.expect("daily traffic"),
        vec![
            DailyTraffic {
                day: day.date_naive(),
                sessions: 3,
                unique_visitors: 2,
                bounced_sessions: 2,
                page_views: 4,
            },
            DailyTraffic {
                day: (day + Duration::days(1)).date_naive(),
                sessions: 1,
                unique_visitors: 1,
                bounced_sessions: 0,
                page_views: 2,
            },
        ]
    );
}
