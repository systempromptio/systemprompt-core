use std::sync::Arc;

use chrono::{Duration, Utc};
use systemprompt_brain::error::{BrainError, UnreplayableReason};
use systemprompt_brain::replay::{ProposalReplay, ReplayService};
use systemprompt_brain::repository::ProposalRepository;
use systemprompt_events::services::durable::{
    DurableOutbox, OutboxConsumer, ReportingFact, SseEvent,
};
use systemprompt_extension::brain::AnalysisWindow;
use systemprompt_identifiers::{Actor, BrainProposalId, UserId};
use systemprompt_models::brain::{
    BRAIN_EVENT_VERSION, BloatAction, BloatDiff, CoverageAction, CoverageNote, ProposalBody,
    ProposalDraft, ProposalKind, ProposalStatus,
};
use systemprompt_test_fixtures::unique_instance;

use crate::events::{Landed, price};
use crate::harness::Harness;
use crate::plane::{PRICING, kind};

const ADMIN: &[&str] = &["admin"];
const OTHER_CONSUMER: &str = "notifications";

fn bloat(kind_id: &str, action: BloatAction) -> ProposalBody {
    ProposalBody::Bloat(BloatDiff {
        kind: kind(kind_id),
        facts: 500,
        injections: 0,
        action,
    })
}

async fn insert(h: &Harness, summary: &str, body: ProposalBody) -> BrainProposalId {
    let draft = ProposalDraft {
        summary: summary.to_owned(),
        body,
    };
    ProposalRepository::insert(h.repos.write_pool(), &draft)
        .await
        .expect("insert proposal")
}

async fn draft(h: &Harness, summary: &str) -> BrainProposalId {
    insert(h, summary, bloat(PRICING, BloatAction::RetireKind)).await
}

async fn stored_replay(h: &Harness, id: &BrainProposalId) -> Option<serde_json::Value> {
    sqlx::query_scalar("SELECT replay FROM brain_proposals WHERE id = $1")
        .bind(id.as_str())
        .fetch_one(&h.pg)
        .await
        .expect("replay column")
}

async fn decision(h: &Harness, id: &BrainProposalId) -> (String, Option<String>, bool) {
    sqlx::query_as::<_, (String, Option<String>, bool)>(
        "SELECT status, decided_by, decided_at IS NOT NULL FROM brain_proposals WHERE id = $1",
    )
    .bind(id.as_str())
    .fetch_one(&h.pg)
    .await
    .expect("proposal row")
}

fn window() -> AnalysisWindow {
    let until = Utc::now() + Duration::minutes(5);
    AnalysisWindow {
        since: until - Duration::days(1),
        until,
    }
}

async fn admin(h: &Harness) -> UserId {
    h.user("admin", ADMIN).await
}

#[tokio::test]
async fn an_admin_approves_an_open_proposal_once() {
    let h = Harness::new("brain_proposal_approve").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let id = draft(&h, "drop pricing").await;

    h.service
        .approve_proposal(&caller, &id)
        .await
        .expect("approve");

    assert_eq!(
        decision(&h, &id).await,
        ("approved".to_owned(), Some(who.as_str().to_owned()), true)
    );
    let again = h.service.approve_proposal(&caller, &id).await;
    assert!(
        matches!(again, Err(BrainError::Forbidden { ref reason }) if reason == "the proposal is not open"),
        "{again:?}"
    );
    let flip = h.service.reject_proposal(&caller, &id).await;
    assert!(
        matches!(flip, Err(BrainError::Forbidden { .. })),
        "{flip:?}"
    );
    assert_eq!(decision(&h, &id).await.0, "approved");
    h.finish().await;
}

#[tokio::test]
async fn an_admin_rejects_an_open_proposal_and_it_leaves_the_open_list() {
    let h = Harness::new("brain_proposal_reject").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let kept = draft(&h, "kept").await;
    let rejected = draft(&h, "rejected").await;

    let open = h.service.proposals(&caller, 10).await.expect("list");
    assert_eq!(open.len(), 2);
    assert!(open.iter().all(|p| p.status == ProposalStatus::Open));

    h.service
        .reject_proposal(&caller, &rejected)
        .await
        .expect("reject");

    assert_eq!(
        decision(&h, &rejected).await,
        ("rejected".to_owned(), Some(who.as_str().to_owned()), true)
    );
    let open = h.service.proposals(&caller, 10).await.expect("list");
    assert_eq!(
        open.iter().map(|p| p.id.clone()).collect::<Vec<_>>(),
        vec![kept.clone()]
    );
    assert_eq!(open[0].summary, "kept");
    assert_eq!(open[0].body.kind(), ProposalKind::ConfigDiff);
    assert_eq!(open[0].decided_by, None);
    assert_eq!(
        h.service.proposals(&caller, 0).await.expect("list").len(),
        0
    );
    h.finish().await;
}

#[tokio::test]
async fn deciding_a_missing_proposal_reports_it_not_found() {
    let h = Harness::new("brain_proposal_missing").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let missing = BrainProposalId::generate();

    let approved = h.service.approve_proposal(&caller, &missing).await;
    assert!(
        matches!(approved, Err(BrainError::ProposalNotFound(ref id)) if *id == missing),
        "{approved:?}"
    );
    let rejected = h.service.reject_proposal(&caller, &missing).await;
    assert!(
        matches!(rejected, Err(BrainError::ProposalNotFound(_))),
        "{rejected:?}"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_non_admin_may_not_list_decide_or_replay_proposals() {
    let h = Harness::new("brain_proposal_refused").await;
    let who = h.user("member", &["user"]).await;
    let caller = Harness::caller(&who, &["user"]);
    let id = draft(&h, "drop pricing").await;
    attach(&h);
    let calls = h.model.calls();

    assert!(matches!(
        h.service.proposals(&caller, 10).await,
        Err(BrainError::Forbidden { .. })
    ));
    assert!(matches!(
        h.service.approve_proposal(&caller, &id).await,
        Err(BrainError::Forbidden { .. })
    ));
    assert!(matches!(
        h.service.reject_proposal(&caller, &id).await,
        Err(BrainError::Forbidden { .. })
    ));
    assert!(matches!(
        h.service.replay_proposal(&caller, &id, window()).await,
        Err(BrainError::Forbidden { .. })
    ));
    assert_eq!(h.model.calls(), calls, "a refused replay calls no model");
    assert_eq!(stored_replay(&h, &id).await, None);
    assert_eq!(decision(&h, &id).await, ("open".to_owned(), None, false));
    h.finish().await;
}

#[tokio::test]
async fn a_non_admin_may_not_read_a_stored_replay() {
    let h = Harness::new("brain_proposal_refused_stored").await;
    let who = admin(&h).await;
    let admin_caller = Harness::caller(&who, ADMIN);
    let member = h.user("member", &["user"]).await;
    let caller = Harness::caller(&member, &["user"]);
    let id = draft(&h, "drop pricing").await;
    attach(&h);
    let window = window();
    h.service
        .replay_proposal(&admin_caller, &id, window)
        .await
        .expect("admin replay");
    let stored = stored_replay(&h, &id).await;
    assert!(
        stored.is_some(),
        "negative control: the admin report is stored"
    );
    let calls = h.model.calls();

    let refused = h.service.replay_proposal(&caller, &id, window).await;

    assert!(
        matches!(refused, Err(BrainError::Forbidden { .. })),
        "{refused:?}"
    );
    assert_eq!(h.model.calls(), calls);
    assert_eq!(stored_replay(&h, &id).await, stored);
    h.finish().await;
}

#[tokio::test]
async fn replay_without_a_configured_replay_is_unavailable() {
    let h = Harness::new("brain_proposal_no_replay").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let id = draft(&h, "retire pricing").await;

    let refused = h.service.replay_proposal(&caller, &id, window()).await;

    assert!(
        matches!(refused, Err(BrainError::ReplayUnavailable)),
        "{refused:?}"
    );
    assert_eq!(stored_replay(&h, &id).await, None);
    h.finish().await;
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

async fn landed_price(h: &Harness, author: &UserId, product: &str) {
    h.model
        .push(serde_json::json!([price(product, "emea", "1200")]));
    h.emit(&Landed::new().event(author)).await;
    h.drain().await;
}

async fn append_for_other_consumer(h: &Harness, author: &UserId) {
    let outbox = DurableOutbox::new(h.pg.clone(), unique_instance());
    let fact = ReportingFact {
        consumer: OTHER_CONSUMER.to_owned(),
        kind: "document.landed".to_owned(),
        version: BRAIN_EVENT_VERSION,
        data: serde_json::to_value(Landed::new().event(author)).expect("brain event"),
    };
    let mut tx = h.pg.begin().await.expect("begin");
    outbox
        .append_on(
            &mut tx,
            &Actor::user(author.clone()),
            SseEvent::FactOnly,
            &fact,
        )
        .await
        .expect("append");
    tx.commit().await.expect("commit");
}

fn unreplayable(
    result: &Result<systemprompt_models::brain::ProposalReplayReport, BrainError>,
) -> Option<&UnreplayableReason> {
    match result {
        Err(BrainError::ProposalUnreplayable { reason, .. }) => Some(reason),
        _ => None,
    }
}

#[tokio::test]
async fn a_raise_materiality_proposal_is_unreplayable_and_stores_nothing() {
    let h = Harness::new("brain_proposal_raise").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let id = insert(&h, "raise", bloat(PRICING, BloatAction::RaiseMateriality)).await;
    attach(&h);
    let calls_before = h.model.calls();

    let refused = h.service.replay_proposal(&caller, &id, window()).await;

    assert!(
        matches!(
            unreplayable(&refused),
            Some(UnreplayableReason::NoConcreteChange)
        ),
        "{refused:?}"
    );
    assert_eq!(h.model.calls(), calls_before);
    assert_eq!(stored_replay(&h, &id).await, None);
    h.finish().await;
}

#[tokio::test]
async fn coverage_extension_and_stale_proposals_are_unreplayable() {
    let h = Harness::new("brain_proposal_no_overlay").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let coverage = insert(
        &h,
        "coverage",
        ProposalBody::Coverage(CoverageNote {
            project: Some("billing".to_owned()),
            recalls: 40,
            empty: 30,
            action: CoverageAction::AddKindOrPathway,
        }),
    )
    .await;
    let extension = insert(
        &h,
        "extension",
        ProposalBody::Extension {
            analysis: "duplicates".to_owned(),
            kind: ProposalKind::FactActions,
            note: serde_json::json!({"actions": []}),
        },
    )
    .await;
    let stale = insert(&h, "stale", bloat("retired_kind", BloatAction::RetireKind)).await;
    attach(&h);

    for id in [&coverage, &extension] {
        let refused = h.service.replay_proposal(&caller, id, window()).await;
        assert!(
            matches!(
                unreplayable(&refused),
                Some(UnreplayableReason::NoOverlay { .. })
            ),
            "{refused:?}"
        );
        assert_eq!(stored_replay(&h, id).await, None);
    }
    let refused = h.service.replay_proposal(&caller, &stale, window()).await;
    assert!(
        matches!(unreplayable(&refused), Some(UnreplayableReason::KindNotDeclared(k)) if k.as_str() == "retired_kind"),
        "{refused:?}"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_decided_proposal_is_unreplayable() {
    let h = Harness::new("brain_proposal_replay_decided").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let approved = draft(&h, "approved").await;
    let rejected = draft(&h, "rejected").await;
    attach(&h);
    h.service
        .approve_proposal(&caller, &approved)
        .await
        .expect("approve");
    h.service
        .reject_proposal(&caller, &rejected)
        .await
        .expect("reject");

    let refused = h
        .service
        .replay_proposal(&caller, &approved, window())
        .await;
    assert!(
        matches!(
            unreplayable(&refused),
            Some(UnreplayableReason::NotOpen(ProposalStatus::Approved))
        ),
        "{refused:?}"
    );
    let refused = h
        .service
        .replay_proposal(&caller, &rejected, window())
        .await;
    assert!(
        matches!(
            unreplayable(&refused),
            Some(UnreplayableReason::NotOpen(ProposalStatus::Rejected))
        ),
        "{refused:?}"
    );
    assert_eq!(stored_replay(&h, &approved).await, None);
    assert_eq!(stored_replay(&h, &rejected).await, None);
    h.finish().await;
}

#[tokio::test]
async fn replay_stores_its_report_on_the_proposal_and_refuses_a_missing_one() {
    let h = Harness::new("brain_proposal_replay").await;
    let who = admin(&h).await;
    let caller = Harness::caller(&who, ADMIN);
    let id = draft(&h, "retire pricing").await;
    attach(&h);

    let report = h
        .service
        .replay_proposal(&caller, &id, window())
        .await
        .expect("replay");

    assert_eq!(report.proposal_id, id);
    assert_eq!(report.baseline.events, 0);
    assert_eq!(report.proposed.events, 0);
    assert_ne!(report.baseline_version, report.proposed_version);
    assert!(report.capture_visible);
    assert_eq!(report.replayed_by, who);
    let stored = stored_replay(&h, &id)
        .await
        .expect("the report is attached");
    assert_eq!(stored, serde_json::to_value(&report).expect("report json"));
    assert_eq!(decision(&h, &id).await.0, "open", "replay decides nothing");

    let missing = BrainProposalId::generate();
    let refused = h.service.replay_proposal(&caller, &missing, window()).await;
    assert!(
        matches!(refused, Err(BrainError::ProposalNotFound(ref m)) if *m == missing),
        "{refused:?}"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_second_replay_of_the_same_window_returns_the_stored_report_without_running() {
    let h = Harness::new("brain_proposal_replay_idem").await;
    let who = admin(&h).await;
    let author = h.user("author", &[]).await;
    let caller = Harness::caller(&who, ADMIN);
    landed_price(&h, &author, "idem").await;
    let id = draft(&h, "retire pricing").await;
    attach(&h);
    h.model
        .push(serde_json::json!([price("idem", "emea", "1300")]));
    let window = window();

    let first = h
        .service
        .replay_proposal(&caller, &id, window)
        .await
        .expect("first replay");
    let calls = h.model.calls();
    let stored = stored_replay(&h, &id).await;
    let second = h
        .service
        .replay_proposal(&caller, &id, window)
        .await
        .expect("second replay");

    assert_eq!(second, first);
    assert_eq!(h.model.calls(), calls, "a stored report spends no tokens");
    assert_eq!(stored_replay(&h, &id).await, stored);

    let other = AnalysisWindow {
        since: window.since - Duration::days(3),
        until: window.since - Duration::days(2),
    };
    let moved = h
        .service
        .replay_proposal(&caller, &id, other)
        .await
        .expect("replay of another window");
    assert_eq!(moved.since, other.since);
    assert_eq!(
        stored_replay(&h, &id).await,
        Some(serde_json::to_value(&moved).expect("report json")),
        "another window overwrites the stored report"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_replay_reads_only_the_brain_consumer_events_and_isolates_the_retired_kind() {
    let h = Harness::new("brain_proposal_replay_scope").await;
    let who = admin(&h).await;
    let author = h.user("author", &[]).await;
    let caller = Harness::caller(&who, ADMIN);
    landed_price(&h, &author, "scoped").await;
    append_for_other_consumer(&h, &author).await;
    let id = draft(&h, "retire pricing").await;
    attach(&h);
    h.model
        .push(serde_json::json!([price("scoped", "emea", "1500")]));
    let facts_before = h.total("brain_facts").await;

    let report = h
        .service
        .replay_proposal(&caller, &id, window())
        .await
        .expect("replay");

    assert_eq!(report.baseline.events, 1, "{report:?}");
    assert_eq!(report.proposed.events, 1, "{report:?}");
    assert_eq!(report.baseline.undecodable + report.proposed.undecodable, 0);
    assert!(
        report.baseline.per_kind.contains_key(&kind(PRICING)),
        "{report:?}"
    );
    assert!(
        !report.proposed.per_kind.contains_key(&kind(PRICING)),
        "{report:?}"
    );
    assert_eq!(h.total("brain_facts").await, facts_before);
    h.finish().await;
}
