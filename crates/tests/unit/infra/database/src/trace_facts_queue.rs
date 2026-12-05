//! The shared ledger trigger body `queue_trace_facts_rows()`, which the AI
//! request, tool call and agent task tables fire, queues a written row's
//! trace except the `system` sentinel. A temporary ledger fires the same
//! function inside a transaction that is rolled back.

use systemprompt_test_fixtures::test_db_pool;

async fn queues(trace_id: &str) -> bool {
    let db = test_db_pool().await;
    let pool = db.write_pool();
    let mut tx = pool.begin().await.unwrap();
    for statement in [
        "CREATE TEMP TABLE ledger_probe (trace_id TEXT) ON COMMIT DROP",
        "CREATE TRIGGER ledger_probe_insert AFTER INSERT ON ledger_probe
         REFERENCING NEW TABLE AS new_rows
         FOR EACH STATEMENT EXECUTE FUNCTION queue_trace_facts_rows()",
    ] {
        sqlx::query(statement).execute(&mut *tx).await.unwrap();
    }
    sqlx::query("SET CONSTRAINTS projection_backlog_staged_flush IMMEDIATE")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("DELETE FROM projection_backlog WHERE projection = 'trace_facts' AND key = $1")
        .bind(trace_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ledger_probe (trace_id) VALUES ($1)")
        .bind(trace_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    let queued = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM projection_backlog WHERE projection = 'trace_facts' AND key = $1)",
    )
    .bind(trace_id)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.rollback().await.unwrap();
    queued
}

#[tokio::test]
async fn a_ledger_row_on_the_system_trace_queues_nothing() {
    assert!(!queues("system").await);
}

#[tokio::test]
async fn a_ledger_row_on_a_trace_is_queued() {
    let trace = format!("ledger-queue-{}", uuid::Uuid::new_v4().simple());
    assert!(queues(&trace).await);
}
