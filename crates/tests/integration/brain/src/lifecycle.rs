use chrono::{Duration, Utc};
use systemprompt_brain::BrainError;
use systemprompt_brain::repository::WorkingSetRepository;
use systemprompt_brain::service::{DisputeOutcome, DisputeResolution};
use systemprompt_models::brain::{FactScope, FactStatus, RevisionChange};

use crate::events::{Landed, price};
use crate::harness::Harness;
use crate::plane::PRICING_REVIEW_DAYS;
use crate::recall_support::{ids, recall};

async fn captured(
    h: &Harness,
    product: &str,
) -> (
    systemprompt_identifiers::UserId,
    systemprompt_models::brain::BrainFact,
) {
    let owner = h.user("owner", &[]).await;
    h.model
        .push(serde_json::json!([price(product, "emea", "1200")]));
    h.emit(&Landed::new().event(&owner)).await;
    h.drain().await;
    let fact = h.only_fact(product).await;
    (owner, fact)
}

#[tokio::test]
async fn the_scope_owner_confirms_and_the_review_clock_restarts_a_stranger_is_refused() {
    let h = Harness::new("brain_lifecycle_confirm").await;
    let (owner, fact) = captured(&h, "acme").await;
    let stranger = h.user("stranger", &[]).await;
    sqlx::query("UPDATE brain_facts SET review_after = now() - interval '1 day' WHERE id = $1")
        .bind(fact.id.as_str())
        .execute(&h.pg)
        .await
        .expect("age the review clock");

    let refused = h
        .service
        .confirm(&Harness::caller(&stranger, &[]), &fact.id)
        .await
        .expect_err("a stranger may not confirm a personal fact");
    assert!(
        matches!(refused, BrainError::NotFound(ref id) if id == &fact.id),
        "a personal fact is not found for a stranger: {refused:?}"
    );
    assert_eq!(h.fact(&fact.id).await.status, FactStatus::Proposed);

    h.service
        .confirm(&Harness::caller(&owner, &[]), &fact.id)
        .await
        .expect("the owner confirms");
    let confirmed = h.fact(&fact.id).await;
    assert_eq!(confirmed.status, FactStatus::Confirmed);
    assert_eq!(confirmed.confirmed_by.as_ref(), Some(&owner));
    let due = confirmed.review_after.expect("review_after reset");
    let expected = Utc::now() + Duration::days(i64::from(PRICING_REVIEW_DAYS));
    assert!(
        (due - expected).num_seconds().abs() < 120,
        "{due} vs {expected}"
    );
    h.finish().await;
}

#[tokio::test]
async fn a_retracted_fact_is_retired_kept_and_never_recalled() {
    let h = Harness::new("brain_lifecycle_retract").await;
    let (owner, fact) = captured(&h, "acme").await;
    let caller = Harness::caller(&owner, &[]);
    h.service.confirm(&caller, &fact.id).await.expect("confirm");
    assert_eq!(
        ids(&recall(&h, &owner, "what does acme cost").await),
        vec![fact.id.clone()],
        "negative control: the confirmed fact is recalled"
    );

    h.service
        .retract(&caller, &fact.id, "superseded by the new price list")
        .await
        .expect("retract");

    assert_eq!(h.fact(&fact.id).await.status, FactStatus::Retired);
    assert!(ids(&recall(&h, &owner, "what does acme cost").await).is_empty());
    h.finish().await;
}

#[tokio::test]
async fn an_erased_fact_leaves_a_tombstone_and_its_identity_is_refused_again() {
    let h = Harness::new("brain_lifecycle_erase").await;
    let (owner, fact) = captured(&h, "acme").await;
    let stranger = h.user("stranger", &[]).await;
    assert!(
        h.service
            .erase(&Harness::caller(&stranger, &[]), &fact.id)
            .await
            .is_err(),
        "a stranger may not erase"
    );

    h.service
        .erase(&Harness::caller(&owner, &[]), &fact.id)
        .await
        .expect("erase");

    assert!(h.fact_ids("acme").await.is_empty());
    assert_eq!(
        h.count(
            "SELECT COUNT(*) FROM brain_tombstones WHERE identity_hash = $1",
            &fact.identity_hash
        )
        .await,
        1
    );
    h.model
        .push(serde_json::json!([price("acme", "emea", "1200")]));
    h.emit(&Landed::new().event(&owner)).await;
    h.drain().await;
    assert!(h.fact_ids("acme").await.is_empty(), "re-extraction refused");
    h.finish().await;
}

#[tokio::test]
async fn an_upheld_dispute_retires_the_fact() {
    let h = Harness::new("brain_lifecycle_dispute").await;
    let (owner, fact) = captured(&h, "acme").await;
    let caller = Harness::caller(&owner, &[]);
    let dispute = h
        .service
        .dispute(&caller, &fact.id, "the price list moved")
        .await
        .expect("dispute");
    assert_eq!(h.fact(&fact.id).await.status, FactStatus::Disputed);

    h.service
        .resolve_dispute(
            &caller,
            &DisputeResolution {
                fact_id: fact.id.clone(),
                dispute_id: dispute,
                outcome: DisputeOutcome::Upheld,
                note: Some("confirmed wrong".to_owned()),
            },
        )
        .await
        .expect("resolve");

    assert_eq!(h.fact(&fact.id).await.status, FactStatus::Retired);
    assert_eq!(
        h.count(
            "SELECT COUNT(*) FROM brain_disputes WHERE fact_id = $1 AND status = 'resolved'",
            fact.id.as_str()
        )
        .await,
        1
    );
    h.finish().await;
}

async fn until_a_lock_waiter(h: &Harness) {
    for _ in 0..200 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pg_locks l JOIN pg_stat_activity a ON a.pid = l.pid \
             WHERE NOT l.granted AND a.datname = current_database() \
             AND a.query ILIKE '%brain_facts%'",
        )
        .fetch_one(&h.pg)
        .await
        .expect("lock waiters");
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("no statement ever waited on the held brain_facts row");
}

#[tokio::test]
async fn a_confirm_waiting_on_a_dispute_in_flight_is_refused_once_it_lands() {
    let h = Harness::new("brain_lifecycle_confirm_race").await;
    let (owner, fact) = captured(&h, "acme").await;
    let mut holder = h.pg.begin().await.expect("begin");
    sqlx::query("SELECT id FROM brain_facts WHERE id = $1 FOR UPDATE")
        .bind(fact.id.as_str())
        .execute(&mut *holder)
        .await
        .expect("hold the fact row");

    let service = h.service.clone();
    let caller = Harness::caller(&owner, &[]);
    let id = fact.id.clone();
    let confirm = tokio::spawn(async move { service.confirm(&caller, &id).await });
    until_a_lock_waiter(&h).await;
    assert!(!confirm.is_finished(), "the confirm waits on the row lock");
    sqlx::query("UPDATE brain_facts SET status = 'disputed' WHERE id = $1")
        .bind(fact.id.as_str())
        .execute(&mut *holder)
        .await
        .expect("dispute in flight");
    holder.commit().await.expect("commit");

    let refused = confirm
        .await
        .expect("join")
        .expect_err("a confirm that lands after a dispute is refused");
    assert!(
        matches!(refused, BrainError::Conflict { .. }),
        "conflict: {refused:?}"
    );
    assert_eq!(h.fact(&fact.id).await.status, FactStatus::Disputed);
    h.finish().await;
}

fn own_key(scope: &FactScope) -> String {
    scope.key().map_or_else(
        || "org".to_owned(),
        |key| format!("{}:{key}", scope.level().as_str()),
    )
}

#[tokio::test]
async fn a_rescope_moves_the_fact_between_working_sets_and_records_one_revision() {
    let h = Harness::new("brain_lifecycle_rescope").await;
    let (owner, fact) = captured(&h, "acme").await;
    let stranger = h.user("stranger", &[]).await;
    let target = FactScope::Project("team".to_owned());
    assert_ne!(fact.scope, target);

    let refused = h
        .service
        .rescope(&Harness::caller(&stranger, &[]), &fact.id, target.clone())
        .await;
    assert!(
        matches!(
            refused,
            Err(BrainError::Forbidden { .. } | BrainError::NotFound(_))
        ),
        "{refused:?}"
    );
    let unprivileged = h
        .service
        .rescope(&Harness::caller(&owner, &[]), &fact.id, target.clone())
        .await;
    assert!(
        matches!(unprivileged, Err(BrainError::Forbidden { .. })),
        "the owner may not enter a project fact without the role: {unprivileged:?}"
    );
    assert_eq!(h.fact(&fact.id).await.scope, fact.scope, "nothing moved");

    let governor = Harness::caller(&owner, &["admin"]);
    let revision = h
        .service
        .rescope(&governor, &fact.id, target.clone())
        .await
        .expect("rescope");
    assert_eq!(revision.change, RevisionChange::Rescoped);
    assert_eq!(revision.revision, fact.revision + 1);
    assert_eq!(revision.actor.as_ref(), Some(&owner));
    let moved = h.fact(&fact.id).await;
    assert_eq!(moved.scope, target);
    assert_eq!(moved.status, fact.status);
    assert_eq!(moved.statement, fact.statement);
    assert_eq!(
        moved.source, fact.source,
        "the source check reads the same source"
    );
    let keys = WorkingSetRepository::keys_for(&h.pg, &fact.id)
        .await
        .expect("keys");
    assert!(keys.contains(&"project:team".to_owned()), "{keys:?}");
    let before = own_key(&fact.scope);
    if before != "org" {
        assert!(
            !keys.contains(&before),
            "the old scope still holds it: {keys:?}"
        );
    }

    let again = h.service.rescope(&governor, &fact.id, target).await;
    assert!(
        matches!(again, Err(BrainError::Conflict { .. })),
        "{again:?}"
    );
    let keyless = h
        .service
        .rescope(&governor, &fact.id, FactScope::Group(" ".to_owned()))
        .await;
    assert!(
        matches!(keyless, Err(BrainError::Conflict { .. })),
        "{keyless:?}"
    );
    h.finish().await;
}
