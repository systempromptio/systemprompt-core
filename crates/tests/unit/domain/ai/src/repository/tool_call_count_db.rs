//! `ai_requests.tool_call_count` is kept by the tool-call statement triggers,
//! and a request an upgrade queued is recounted from its tool calls by
//! `refresh_ai_request_tool_call_count`, which writes only rows that differ.

use super::{bootstrapped_pool, seed_request, user};
use systemprompt_ai::repository::AiRequestRepository;

async fn stored_count(
    repo: &AiRequestRepository,
    id: &systemprompt_identifiers::AiRequestId,
) -> i64 {
    repo.count_children_for_requests(std::slice::from_ref(id))
        .await
        .expect("child counts")
        .first()
        .map(|c| c.tool_calls)
        .expect("one row")
}

#[tokio::test]
async fn tool_call_count_follows_writes_and_refresh_recounts_a_queued_request() {
    let db = bootstrapped_pool().await;
    let pool = db.write_pool();
    let id = seed_request(&db, &user()).await;
    let repo = AiRequestRepository::new(&db);

    for seq in 0..3 {
        sqlx::query(
            "INSERT INTO ai_request_tool_calls (request_id, tool_name, tool_input, sequence_number) \
             VALUES ($1, 'lookup', '{}', $2)",
        )
        .bind(id.as_str())
        .bind(seq)
        .execute(&*pool)
        .await
        .expect("insert tool call");
    }
    assert_eq!(
        stored_count(&repo, &id).await,
        3,
        "the insert trigger counts"
    );

    sqlx::query("DELETE FROM ai_request_tool_calls WHERE request_id = $1 AND sequence_number = 0")
        .bind(id.as_str())
        .execute(&*pool)
        .await
        .expect("delete tool call");
    assert_eq!(
        stored_count(&repo, &id).await,
        2,
        "the delete trigger subtracts"
    );

    sqlx::query("UPDATE ai_requests SET tool_call_count = 0 WHERE id = $1")
        .bind(id.as_str())
        .execute(&*pool)
        .await
        .expect("reset, as an upgrade finds the request");
    let keys = vec![id.as_str().to_owned()];
    let written: i64 = sqlx::query_scalar("SELECT refresh_ai_request_tool_call_count($1)")
        .bind(&keys)
        .fetch_one(&*pool)
        .await
        .expect("refresh");
    assert_eq!(written, 1, "the refresh writes the stale row");
    assert_eq!(stored_count(&repo, &id).await, 2, "the refresh recounts");

    let again: i64 = sqlx::query_scalar("SELECT refresh_ai_request_tool_call_count($1)")
        .bind(&keys)
        .fetch_one(&*pool)
        .await
        .expect("refresh again");
    assert_eq!(again, 0, "a current row is not rewritten");
}
