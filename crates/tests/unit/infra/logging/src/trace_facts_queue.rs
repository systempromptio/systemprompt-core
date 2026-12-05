//! The logs trigger queues a written row's trace for the trace facts
//! projection, except the `system` sentinel, which belongs to no trace.

use systemprompt_test_fixtures::test_db_pool;

async fn insert_log(pool: &sqlx::PgPool, trace_id: &str) -> String {
    let id = format!("trace-queue-{}", uuid::Uuid::new_v4().simple());
    sqlx::query(
        "INSERT INTO logs (id, level, module, message, trace_id, user_id)
         VALUES ($1, 'INFO', 'systemprompt_api::gateway', 'GET /v1/bridge/notifications -> 200', $2, 'trace-queue-user')",
    )
    .bind(&id)
    .bind(trace_id)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn queued(pool: &sqlx::PgPool, key: &str) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM projection_backlog WHERE projection = 'trace_facts' AND key = $1)",
    )
    .bind(key)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn delete_log(pool: &sqlx::PgPool, id: &str) {
    sqlx::query("DELETE FROM logs WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
}

async fn forget(pool: &sqlx::PgPool, id: &str, key: &str) {
    delete_log(pool, id).await;
    sqlx::query("DELETE FROM projection_backlog WHERE projection = 'trace_facts' AND key = $1")
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_system_trace_row_queues_nothing() {
    let db = test_db_pool().await;
    let pool = db.write_pool();
    sqlx::query(
        "DELETE FROM projection_backlog WHERE projection = 'trace_facts' AND key = 'system'",
    )
    .execute(pool.as_ref())
    .await
    .unwrap();

    let id = insert_log(&pool, "system").await;
    let queued_on_insert = queued(&pool, "system").await;
    delete_log(&pool, &id).await;
    let queued_on_delete = queued(&pool, "system").await;
    forget(&pool, &id, "system").await;

    assert!(!queued_on_insert, "the system sentinel was queued");
    assert!(!queued_on_delete, "deleting a system row queued it");
}

#[tokio::test]
async fn a_traced_row_is_queued() {
    let db = test_db_pool().await;
    let pool = db.write_pool();
    let trace = format!("trace-queue-{}", uuid::Uuid::new_v4().simple());

    let id = insert_log(&pool, &trace).await;
    let was_queued = queued(&pool, &trace).await;
    forget(&pool, &id, &trace).await;

    assert!(was_queued, "a traced log row was not queued");
}
