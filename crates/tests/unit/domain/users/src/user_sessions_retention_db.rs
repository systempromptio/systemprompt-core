//! The users member's `user_sessions` retention purge deletes a session only
//! once both its last activity and its expiry are before the cutoff.

use chrono::{Duration, Utc};
use systemprompt_database::DbPool;
use systemprompt_extension::RetentionTarget;
use systemprompt_identifiers::{Actor, SessionId, UserId};
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};
use systemprompt_traits::{Dependencies, JobContext, RetentionPurge};
use systemprompt_users::SessionRepository;
use systemprompt_users::jobs::UserSessionsPurge;
use uuid::Uuid;

use super::session_support::{delete_session, seed_session, unique_session_id};

async fn age(pool: &DbPool, session_id: &SessionId, idle_days: i32, expired_days: i32) {
    sqlx::query(
        "UPDATE user_sessions SET last_activity_at = NOW() - make_interval(days => $2), \
         expires_at = NOW() - make_interval(days => $3) WHERE session_id = $1",
    )
    .bind(session_id.as_str())
    .bind(idle_days)
    .bind(expired_days)
    .execute(&*pool.write_pool())
    .await
    .expect("age session");
}

async fn exists(pool: &DbPool, session_id: &SessionId) -> bool {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM user_sessions WHERE session_id = $1)")
        .bind(session_id.as_str())
        .fetch_one(&*pool.write_pool())
        .await
        .expect("probe session")
}

#[tokio::test]
async fn idle_expired_sessions_go_and_live_ones_stay() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = SessionRepository::new(&pool);
    let stale = unique_session_id();
    let unexpired = unique_session_id();
    let active = unique_session_id();
    for sid in [&stale, &unexpired, &active] {
        seed_session(&repo, sid, &format!("fp-{}", Uuid::new_v4())).await;
    }
    age(&pool, &stale, 4000, 4000).await;
    age(&pool, &unexpired, 4000, -30).await;

    assert_eq!(
        UserSessionsPurge.table(),
        RetentionTarget::UserSessions.table()
    );
    let actor = Actor::job(UserId::new("user-sessions-retention"), "test".to_owned());
    let ctx = JobContext::new(actor, Dependencies::new().with(pool.clone()));
    let cutoff = Utc::now() - Duration::days(90);
    let mut deleted = 0;
    loop {
        let batch = UserSessionsPurge
            .purge_before(&ctx, cutoff, 5000)
            .await
            .expect("purge");
        deleted += batch;
        if batch < 5000 {
            break;
        }
    }

    assert!(deleted >= 1);
    assert!(
        !exists(&pool, &stale).await,
        "an idle, expired session is purged"
    );
    assert!(
        exists(&pool, &unexpired).await,
        "a session a client can still present is kept"
    );
    assert!(exists(&pool, &active).await, "an active session is kept");

    for sid in [&unexpired, &active] {
        delete_session(&pool, sid).await;
    }
}
