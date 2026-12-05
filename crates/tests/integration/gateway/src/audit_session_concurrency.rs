//! Concurrent gateway turns on one session: admissions, each in its own
//! conversation, interleaved with completion settlements that store the
//! assistant turn. Every one commits — no deadlock reaches the caller — and the
//! gateway-session rollup counts every request and message once.

use std::sync::Arc;

use anyhow::Context;
use bytes::Bytes;
use futures::future::join_all;
use systemprompt_ai::repository::UpsertPayloadParams;
use systemprompt_ai::repository::ai_requests::{
    SettleCompletion, SettlementOutcome, SettlementUsage, UsageSource,
};
use systemprompt_gateway::{GatewayAudit, GatewayRepositories};
use systemprompt_identifiers::{AiRequestId, UserId};

use crate::quota_accounting::{gateway_repos_in, private_journal_dir, request_ctx};
use crate::support::{minimal_request, seed_user, session_for, setup_db};

const TURNS: usize = 24;

async fn turn(repos: Arc<GatewayRepositories>, user_id: UserId) -> anyhow::Result<()> {
    let id = AiRequestId::generate();
    let audit = GatewayAudit::new(&repos, request_ctx(user_id.clone(), id.clone()));
    audit
        .open(
            &minimal_request(None, "concurrent turn"),
            &Bytes::from_static(b"{}"),
        )
        .await
        .context("open")?;
    audit.commit_admission().await.context("admission")?;
    let completion = SettleCompletion {
        usage: SettlementUsage {
            input_tokens: 3,
            output_tokens: 2,
            tokens_used: 5,
            ..Default::default()
        },
        cost_microdollars: 1,
        latency_ms: 4,
        upstream_latency_ms: Some(3),
        finish_reason: Some("stop"),
        payload: UpsertPayloadParams {
            body: None,
            excerpt: Some("done"),
            truncated: false,
            bytes: Some(4),
            sha256: Some("concurrent-turn"),
        },
        assistant_text: Some("done"),
        tool_calls: &[],
        next_message_sequence: Some(1),
        usage_source: UsageSource::Reported,
    };
    repos
        .requests
        .settle(&id, &user_id, SettlementOutcome::Completed(completion))
        .await
        .context("settlement")
}

#[tokio::test]
async fn concurrent_turns_on_one_session_never_surface_a_deadlock() {
    let db = setup_db().await;
    let user_id = seed_user(&db).await;
    let repos = Arc::new(gateway_repos_in(&db, &private_journal_dir()));

    let tasks = (0..TURNS).map(|_| tokio::spawn(turn(Arc::clone(&repos), user_id.clone())));
    let failures: Vec<String> = join_all(tasks)
        .await
        .into_iter()
        .map(|joined| joined.expect("turn task joins"))
        .filter_map(Result::err)
        .map(|error| format!("{error:#}"))
        .collect();
    assert!(failures.is_empty(), "turns failed: {failures:#?}");

    let (requests, messages): (i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(request_count), 0)::bigint, COALESCE(SUM(message_count), 0)::bigint \
         FROM ai_gateway_session_rollup_hourly WHERE session_id = $1",
    )
    .bind(session_for(&user_id).as_str())
    .fetch_one(db.pool().as_ref())
    .await
    .expect("session rollup");
    let turns = i64::try_from(TURNS).expect("turn count");
    assert_eq!(requests, turns, "one rollup request per turn");
    assert_eq!(
        messages,
        2 * turns,
        "the user and assistant message of every turn"
    );
}
