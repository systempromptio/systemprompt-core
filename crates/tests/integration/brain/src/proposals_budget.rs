use std::sync::Arc;

use chrono::{Duration, Utc};
use systemprompt_brain::error::BrainError;
use systemprompt_brain::replay::{ProposalReplay, ReplayService};
use systemprompt_brain::repository::ProposalRepository;
use systemprompt_events::services::durable::OutboxConsumer;
use systemprompt_extension::brain::AnalysisWindow;
use systemprompt_identifiers::BrainProposalId;
use systemprompt_models::brain::{BloatAction, BloatDiff, ProposalBody, ProposalDraft};

use crate::events::{Landed, price};
use crate::fakes::{MODEL_TOKENS_IN, MODEL_TOKENS_OUT};
use crate::harness::{Harness, Setup};
use crate::plane::{OWNERSHIP, kind};

const ADMIN: &[&str] = &["admin"];

fn call_tokens() -> u64 {
    u64::from(MODEL_TOKENS_IN) + u64::from(MODEL_TOKENS_OUT)
}

fn attach(h: &Harness) {
    let service = ReplayService::new(
        Arc::clone(&h.repos),
        OutboxConsumer::new(h.pg.clone()),
        h.seams.clone(),
        h.profile.clone(),
    );
    assert!(h.service.attach_replay(ProposalReplay {
        service: Arc::new(service),
        model: Arc::clone(&h.model) as _,
    }));
}

async fn retire_ownership(h: &Harness) -> BrainProposalId {
    let draft = ProposalDraft {
        summary: "retire ownership".to_owned(),
        body: ProposalBody::Bloat(BloatDiff {
            kind: kind(OWNERSHIP),
            facts: 500,
            injections: 0,
            action: BloatAction::RetireKind,
        }),
    };
    ProposalRepository::insert(h.repos.write_pool(), &draft)
        .await
        .expect("insert proposal")
}

async fn ledger(h: &Harness) -> (i64, i64) {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT COALESCE(SUM(input_tokens + output_tokens), 0)::bigint, \
                COUNT(*) FILTER (WHERE extractor = 'replay') FROM brain_extractions",
    )
    .fetch_one(&h.pg)
    .await
    .expect("token ledger")
}

async fn stored_replay(h: &Harness, id: &BrainProposalId) -> Option<serde_json::Value> {
    sqlx::query_scalar("SELECT replay FROM brain_proposals WHERE id = $1")
        .bind(id.as_str())
        .fetch_one(&h.pg)
        .await
        .expect("replay column")
}

fn window(days_back: i64) -> AnalysisWindow {
    let until = Utc::now() + Duration::minutes(5) - Duration::days(days_back);
    AnalysisWindow {
        since: until - Duration::days(1),
        until,
    }
}

#[tokio::test]
async fn replay_spend_is_charged_to_the_daily_budget_and_a_spent_budget_refuses_the_next_replay() {
    let call = call_tokens();
    let mut setup = Setup::default();
    setup.profile.extraction.daily_token_budget = 3 * call;
    let h = Harness::with("brain_proposal_replay_budget", setup).await;
    let who = h.user("admin", ADMIN).await;
    let author = h.user("author", &[]).await;
    let caller = Harness::caller(&who, ADMIN);
    h.model
        .push(serde_json::json!([price("budget", "emea", "1200")]));
    h.emit(&Landed::new().event(&author)).await;
    h.drain().await;
    let id = retire_ownership(&h).await;
    attach(&h);
    assert_eq!(ledger(&h).await, (i64::try_from(call).expect("tokens"), 0));

    let first = h
        .service
        .replay_proposal(&caller, &id, window(0))
        .await
        .expect("the first replay fits the budget");

    assert_eq!(first.baseline.tokens, call, "{first:?}");
    assert_eq!(first.proposed.tokens, call, "{first:?}");
    assert_eq!(
        ledger(&h).await,
        (i64::try_from(3 * call).expect("tokens"), 2),
        "both runs' spend survives the rollback in the ledger"
    );
    let calls = h.model.calls();
    let stored = stored_replay(&h, &id).await;

    let refused = h.service.replay_proposal(&caller, &id, window(3)).await;

    assert!(
        matches!(refused, Err(BrainError::BudgetExhausted)),
        "{refused:?}"
    );
    assert_eq!(h.model.calls(), calls, "a refused replay calls no model");
    assert_eq!(stored_replay(&h, &id).await, stored);
    h.finish().await;
}

async fn spend_outside_replay(h: &Harness, tokens: u64) {
    sqlx::query(
        "INSERT INTO brain_extractions \
             (id, outbox_id, pipeline_version, extractor, kind, raw_output, input_tokens, output_tokens) \
         VALUES ($1, $1, 'live', 'live', 'live', '{}'::jsonb, $2, 0)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(i32::try_from(tokens).expect("tokens"))
    .execute(&h.pg)
    .await
    .expect("spend outside replay");
}

#[tokio::test]
async fn concurrent_replays_never_spend_past_the_daily_budget() {
    let call = call_tokens();
    let daily = 8 * call;
    let mut setup = Setup::default();
    setup.profile.extraction.daily_token_budget = daily;
    let h = Harness::with("brain_proposal_replay_concurrent", setup).await;
    let who = h.user("admin", ADMIN).await;
    let author = h.user("author", &[]).await;
    let caller = Harness::caller(&who, ADMIN);
    h.model
        .push(serde_json::json!([price("budget", "emea", "1200")]));
    h.emit(&Landed::new().event(&author)).await;
    h.drain().await;
    spend_outside_replay(&h, 5 * call).await;
    let (first_id, second_id) = (retire_ownership(&h).await, retire_ownership(&h).await);
    attach(&h);
    assert_eq!(
        ledger(&h).await.0,
        i64::try_from(6 * call).expect("tokens"),
        "two runs' worth of budget is left"
    );

    let (first, second) = tokio::join!(
        h.service.replay_proposal(&caller, &first_id, window(0)),
        h.service.replay_proposal(&caller, &second_id, window(0)),
    );

    let budget_bit = [&first, &second]
        .iter()
        .filter(|outcome| match outcome {
            Err(BrainError::BudgetExhausted) => true,
            Ok(report) => [&report.baseline, &report.proposed]
                .iter()
                .any(|run| run.failed > 0 && run.tokens == (run.events - run.failed) * call),
            Err(_) => false,
        })
        .count();
    assert!(
        budget_bit >= 1,
        "at least one replay is refused or has runs the spent budget failed: {first:?} {second:?}"
    );
    let (spent, _) = ledger(&h).await;
    assert!(
        spent <= i64::try_from(daily).expect("tokens"),
        "concurrent replays draw on reserved budget, never the same tokens: {spent} of {daily}"
    );
    h.finish().await;
}
