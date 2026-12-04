//! A member's classifier reads its candidates through `SessionCandidates`:
//! user agents containing a needle, empty or templated user agents, and
//! fingerprints rotating across distinct IPs. Each read returns only
//! sessions no other signal has classified, inside the window and limit.

use chrono::{Duration, Utc};
use systemprompt_database::DbPool;
use systemprompt_identifiers::{Actor, SessionId, UserId};
use systemprompt_models::analytics::BehavioralBotReason;
use systemprompt_test_fixtures::{ensure_test_bootstrap, test_db_pool};
use systemprompt_traits::session_store::SessionNetwork;
use systemprompt_traits::{Dependencies, JobContext};
use systemprompt_users::SessionRepository;
use systemprompt_users::contract::{
    CandidateWindow, FingerprintRotation, SessionCandidate, SessionCandidates,
};
use uuid::Uuid;

use super::session_support::{base_params, delete_session, unique_session_id};

const WINDOW: CandidateWindow = CandidateWindow::new(30, 10_000);

async fn seed(
    repo: &SessionRepository,
    fingerprint: &str,
    ip: &str,
    user_agent: &str,
) -> SessionId {
    let sid = unique_session_id();
    let mut params = base_params(&sid, Some(fingerprint), Utc::now() + Duration::hours(1));
    params.network = SessionNetwork {
        ip_address: Some(ip),
        user_agent: Some(user_agent),
        ..SessionNetwork::default()
    };
    repo.create_session(&params).await.expect("seed session");
    sid
}

fn ids_in(candidates: &[SessionCandidate], seeded: &[SessionId]) -> Vec<SessionId> {
    let mut ids: Vec<SessionId> = candidates
        .iter()
        .filter(|c| seeded.contains(&c.session_id))
        .map(|c| c.session_id.clone())
        .collect();
    ids.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    ids
}

fn sorted(mut ids: Vec<SessionId>) -> Vec<SessionId> {
    ids.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    ids
}

async fn cleanup(pool: &DbPool, ids: &[SessionId]) {
    for sid in ids {
        delete_session(pool, sid).await;
    }
}

#[tokio::test]
async fn user_agent_needles_match_unclassified_sessions_literally() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = SessionRepository::new(&pool);
    let tag = Uuid::new_v4().simple().to_string();
    let crawler = format!("Mozilla/5.0 NotebookLM-{tag}");
    let hit = seed(&repo, &format!("fp-{tag}-a"), "10.0.0.1", &crawler).await;
    let flagged = seed(&repo, &format!("fp-{tag}-b"), "10.0.0.2", &crawler).await;
    let lookalike = format!("NotebookLMx{tag}");
    let wildcard = seed(&repo, &format!("fp-{tag}-c"), "10.0.0.3", &lookalike).await;
    repo.mark_as_behavioral_bot(&flagged, BehavioralBotReason::GhostSession)
        .await
        .expect("core reason");

    let candidates = SessionCandidates::new(&pool);
    let needle = format!("NotebookLM-{tag}");
    let found = candidates
        .by_user_agent(&[needle.as_str(), "_never_"], WINDOW)
        .await
        .expect("read");
    let seeded = [hit.clone(), flagged.clone(), wildcard.clone()];
    assert_eq!(ids_in(&found, &seeded), vec![hit.clone()]);
    let row = found.iter().find(|c| c.session_id == hit).expect("hit row");
    assert_eq!(row.user_agent.as_deref(), Some(crawler.as_str()));
    assert_eq!(row.ip_address.as_deref(), Some("10.0.0.1"));
    assert!(
        candidates
            .by_user_agent(&[], WINDOW)
            .await
            .expect("read")
            .is_empty()
    );

    cleanup(&pool, &seeded).await;
}

#[tokio::test]
async fn empty_and_templated_user_agents_are_candidates() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = SessionRepository::new(&pool);
    let tag = Uuid::new_v4().simple().to_string();
    let template = format!("{{{{ua}}}}-{tag}");
    let templated = seed(&repo, &format!("fp-{tag}-a"), "10.0.1.1", &template).await;
    let empty = seed(&repo, &format!("fp-{tag}-b"), "10.0.1.2", "").await;
    let browser = seed(&repo, &format!("fp-{tag}-c"), "10.0.1.3", "Mozilla/5.0").await;

    let actor = Actor::job(UserId::new("session-candidates-test"), "test".to_owned());
    let ctx = JobContext::new(
        actor,
        Dependencies::new().with(std::sync::Arc::clone(&pool)),
    );
    let candidates = SessionCandidates::from_context(&ctx).expect("pool in context");
    let found = candidates
        .with_templated_user_agent(WINDOW)
        .await
        .expect("read");
    let seeded = [templated.clone(), empty.clone(), browser.clone()];
    assert_eq!(ids_in(&found, &seeded), sorted(vec![templated, empty]));

    cleanup(&pool, &seeded).await;
}

#[tokio::test]
async fn fingerprints_rotating_across_distinct_ips_are_candidates() {
    ensure_test_bootstrap();
    let pool = test_db_pool().await;
    let repo = SessionRepository::new(&pool);
    let tag = Uuid::new_v4().simple().to_string();
    let rotating_fp = format!("fp-{tag}-rotating");
    let pinned_fp = format!("fp-{tag}-pinned");
    let mut rotating = Vec::new();
    let mut pinned = Vec::new();
    for i in 0..10 {
        rotating.push(seed(&repo, &rotating_fp, &format!("10.2.0.{i}"), "Mozilla/5.0").await);
        pinned.push(seed(&repo, &pinned_fp, "10.3.0.1", "Mozilla/5.0").await);
    }
    repo.mark_as_behavioral_bot(&rotating[0], BehavioralBotReason::GhostSession)
        .await
        .expect("core reason");

    let candidates = SessionCandidates::new(&pool);
    let seeded: Vec<SessionId> = rotating.iter().chain(pinned.iter()).cloned().collect();
    let found = candidates
        .by_fingerprint_rotation(FingerprintRotation::new(10, 95), WINDOW)
        .await
        .expect("read");
    assert_eq!(ids_in(&found, &seeded), sorted(rotating[1..].to_vec()));
    assert!(
        found
            .iter()
            .filter(|c| seeded.contains(&c.session_id))
            .all(|c| c.fingerprint_hash.as_deref() == Some(rotating_fp.as_str()))
    );

    let too_many = candidates
        .by_fingerprint_rotation(FingerprintRotation::new(11, 95), WINDOW)
        .await
        .expect("read");
    assert!(ids_in(&too_many, &seeded).is_empty());

    let limited = candidates
        .by_fingerprint_rotation(
            FingerprintRotation::new(10, 95),
            CandidateWindow::new(30, 2),
        )
        .await
        .expect("read");
    assert!(limited.len() <= 2);

    cleanup(&pool, &seeded).await;
}
