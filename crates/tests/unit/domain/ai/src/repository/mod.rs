// DB-backed tests for the AI domain repository layer.

mod ai_gateway_policies;
mod ai_quota_buckets;
mod ai_request_client_evidence;
mod ai_request_payloads;
mod ai_request_settlement;
mod ai_request_trace;
mod ai_requests;
mod ai_requests_status_check_db;
mod ai_safety_findings;
mod nul_text;
mod personal_credentials;
mod quota_usage;
mod thought_signatures_db;
mod tool_call_count_db;
mod usage_report_costs;
mod usage_report_per_user;
mod usage_report_reasoning;
use systemprompt_models::origin::RequestOrigin;

use systemprompt_ai::models::AiRequestRecord;
use systemprompt_database::DbPool;
use systemprompt_identifiers::{AiRequestId, ContextId, UserId};
use systemprompt_test_fixtures::{
    ensure_test_bootstrap, seed_user_row, test_db_pool, unique_user_id, usage,
};

pub(crate) async fn bootstrapped_pool() -> DbPool {
    ensure_test_bootstrap();
    test_db_pool().await
}

// Seed a user and a pending ai_requests row so child tables (payloads,
// safety findings, messages, tool calls) have a valid FK target.
pub(crate) async fn seed_request(pool: &DbPool, user_id: &UserId) -> AiRequestId {
    let email = format!("{}@ai.invalid", user_id.as_str());
    seed_user_row(pool, user_id, &email)
        .await
        .expect("seed user");
    let repo = systemprompt_ai::repository::AiRequestRepository::new(pool);
    let record = AiRequestRecord::builder(
        AiRequestId::generate(),
        user_id.clone(),
        ContextId::generate(),
        RequestOrigin::INTERNAL,
    )
    .provider("anthropic")
    .model("claude-3-opus")
    .build();
    repo.insert(&record).await.expect("insert request")
}

pub(crate) fn user() -> UserId {
    unique_user_id("ai-repo")
}

pub(crate) fn completed_record(user_id: &UserId) -> AiRequestRecord {
    AiRequestRecord::builder(
        AiRequestId::generate(),
        user_id.clone(),
        ContextId::generate(),
        RequestOrigin::INTERNAL,
    )
    .provider("anthropic")
    .model("claude-3-opus")
    .usage(Some(
        usage()
            .input(100)
            .output(50)
            .cache_read(20)
            .cache_creation(10)
            .build(),
    ))
    .streaming(false)
    .cost(1_500)
    .latency(420)
    .completed()
    .build()
}
