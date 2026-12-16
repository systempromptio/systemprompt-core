//! Retention marks: a stream is truncated only when retention deleted an event
//! of its own type, on its own server, after its cursor.

use chrono::{Duration, Utc};
use serde_json::Map;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{McpEventKey, McpServerId};
use systemprompt_mcp::repository::{McpEventRepository, NewEvent};
use systemprompt_models::mcp::EventAudience;
use systemprompt_test_fixtures::test_db_pool;

fn server(prefix: &str) -> McpServerId {
    McpServerId::new(format!("{prefix}-{}", uuid::Uuid::new_v4()))
}

async fn publish(repo: &McpEventRepository, server: &McpServerId, name: &str) -> i64 {
    repo.publish(
        server,
        NewEvent {
            name,
            key: &McpEventKey::new(uuid::Uuid::new_v4().to_string()),
            audience: &EventAudience::Everyone,
            data: Map::new(),
        },
    )
    .await
    .expect("publish")
    .cursor
}

async fn age(db: &DbPool, server: &McpServerId, through: i64) {
    sqlx::query(
        "UPDATE mcp_events SET occurred_at = now() - interval '30 days' \
         WHERE server_name = $1 AND seq <= $2",
    )
    .bind(server.as_str())
    .bind(through)
    .execute(db.pool().as_ref())
    .await
    .expect("age events");
}

async fn retain(repo: &McpEventRepository) {
    repo.delete_older_than(Utc::now() - Duration::days(20))
        .await
        .expect("retention");
}

#[tokio::test]
async fn a_quiet_type_is_not_truncated_by_retention_of_a_noisy_one() {
    let db = test_db_pool().await;
    let repo = McpEventRepository::new(&db);
    let srv = server("retention-mixed");
    let quiet_last = publish(&repo, &srv, "quiet").await;
    let mut noisy_last = 0;
    for _ in 0..3 {
        noisy_last = publish(&repo, &srv, "noisy").await;
    }
    age(&db, &srv, noisy_last).await;
    let quiet_next = publish(&repo, &srv, "quiet").await;
    retain(&repo).await;

    assert!(
        !repo
            .purged_after(&srv, "quiet", quiet_last)
            .await
            .expect("read")
    );
    assert!(
        repo.purged_after(&srv, "noisy", quiet_last)
            .await
            .expect("read")
    );
    assert!(
        !repo
            .purged_after(&srv, "noisy", noisy_last)
            .await
            .expect("read")
    );
    let replay = repo
        .list_after(systemprompt_mcp::repository::EventRead {
            server: &srv,
            name: "quiet",
            user: None,
            after: quiet_last,
            limit: 10,
        })
        .await
        .expect("replay");
    assert_eq!(
        replay.iter().map(|e| e.cursor).collect::<Vec<_>>(),
        [quiet_next]
    );
}

#[tokio::test]
async fn a_lost_event_of_the_own_type_is_truncated_and_a_later_cursor_is_not() {
    let db = test_db_pool().await;
    let repo = McpEventRepository::new(&db);
    let srv = server("retention-own");
    let first = publish(&repo, &srv, "kind").await;
    let second = publish(&repo, &srv, "kind").await;
    age(&db, &srv, second).await;
    retain(&repo).await;

    assert!(repo.purged_after(&srv, "kind", first).await.expect("read"));
    assert!(
        repo.purged_after(&srv, "kind", first - 1)
            .await
            .expect("read")
    );
    assert!(!repo.purged_after(&srv, "kind", second).await.expect("read"));
}

#[tokio::test]
async fn retention_on_one_server_does_not_truncate_the_same_type_on_another() {
    let db = test_db_pool().await;
    let repo = McpEventRepository::new(&db);
    let aged = server("retention-aged");
    let fresh = server("retention-fresh");
    let fresh_cursor = publish(&repo, &fresh, "shared").await;
    let gone = publish(&repo, &aged, "shared").await;
    age(&db, &aged, gone).await;
    retain(&repo).await;

    assert!(repo.purged_after(&aged, "shared", 0).await.expect("read"));
    assert!(!repo.purged_after(&fresh, "shared", 0).await.expect("read"));
    assert!(
        !repo
            .purged_after(&fresh, "shared", fresh_cursor)
            .await
            .expect("read")
    );
}
