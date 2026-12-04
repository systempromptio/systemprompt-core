//! DB-backed tests for rule validity windows carried by
//! [`AccessControlRepository::apply_entity_changes`]: the window lands in the
//! same transaction as the rule, an expired rule is invisible to the
//! resolver's reads, and [`AccessControlRepository::delete_expired_rules`]
//! removes it.

use chrono::{Duration, Utc};
use systemprompt_database::DbPool;
use systemprompt_governance::authz::{
    Access, AccessControlRepository, EntityChanges, EntityKind, EntityUpsert, RuleCorrection,
    RuleType, RuleUpsert,
};
use systemprompt_test_fixtures::test_db_pool;
use uuid::Uuid;

const KIND: EntityKind = EntityKind::Skill;
const SOURCE: &str = "code:test-validity";

async fn fixture() -> (AccessControlRepository, DbPool, String) {
    let db = test_db_pool().await;
    let repo = AccessControlRepository::new(&db);
    (
        repo,
        db,
        format!("authz-validity-{}", Uuid::new_v4().simple()),
    )
}

async fn cleanup(db: &DbPool, entity_id: &str) {
    let pg = db.write_pool();
    sqlx::query("DELETE FROM access_control_rules WHERE entity_type = $1 AND entity_id = $2")
        .bind(KIND.as_str())
        .bind(entity_id)
        .execute(&*pg)
        .await
        .expect("cleanup rules");
    sqlx::query("DELETE FROM access_control_entities WHERE entity_type = $1 AND entity_id = $2")
        .bind(KIND.as_str())
        .bind(entity_id)
        .execute(&*pg)
        .await
        .expect("cleanup entities");
}

fn entity(id: &str) -> EntityUpsert<'_> {
    EntityUpsert {
        kind: KIND,
        entity_id: id,
        default_included: false,
        source: SOURCE,
    }
}

fn rule<'a>(
    id: &'a str,
    value: &'a str,
    valid_until: Option<chrono::DateTime<Utc>>,
) -> RuleUpsert<'a> {
    RuleUpsert {
        kind: KIND,
        entity_id: id,
        rule_type: RuleType::ROLE,
        rule_value: value,
        access: Access::Allow,
        justification: None,
        source: SOURCE,
        valid_until,
    }
}

#[tokio::test]
async fn upsert_and_correction_write_the_window_with_the_rule() {
    let (repo, db, id) = fixture().await;
    let until = Utc::now() + Duration::days(7);
    let written = repo
        .apply_entity_changes(&EntityChanges {
            entity_upserts: vec![entity(&id)],
            rule_upserts: vec![rule(&id, "admin", Some(until))],
            ..EntityChanges::default()
        })
        .await
        .expect("apply");
    let rule_id = written.upserted_rule_ids[0].clone();

    let records = repo
        .list_rule_records(Some(KIND), Some(&id))
        .await
        .expect("records");
    let stored = records[0].valid_until.expect("window stored");
    assert!((stored - until).num_seconds().abs() < 1);

    repo.apply_entity_changes(&EntityChanges {
        rule_corrections: vec![RuleCorrection {
            rule_id: &rule_id,
            access: Access::Allow,
            justification: None,
            source: SOURCE,
            valid_until: None,
        }],
        ..EntityChanges::default()
    })
    .await
    .expect("correct");
    let records = repo
        .list_rule_records(Some(KIND), Some(&id))
        .await
        .expect("records");
    assert_eq!(
        records[0].valid_until, None,
        "a correction reopens the window"
    );

    cleanup(&db, &id).await;
}

#[tokio::test]
async fn a_failed_apply_rolls_back_the_window_with_the_rule() {
    let (repo, db, id) = fixture().await;
    let orphan = format!("{id}-orphan");
    let until = Utc::now() + Duration::days(1);
    let result = repo
        .apply_entity_changes(&EntityChanges {
            entity_upserts: vec![entity(&id)],
            rule_upserts: vec![
                rule(&id, "admin", Some(until)),
                rule(&orphan, "admin", None),
            ],
            ..EntityChanges::default()
        })
        .await;
    assert!(result.is_err(), "the orphan rule fails the foreign key");
    assert!(
        repo.list_rule_records(Some(KIND), Some(&id))
            .await
            .expect("records")
            .is_empty(),
        "neither the rule nor its window survives"
    );
    cleanup(&db, &id).await;
}

#[tokio::test]
async fn an_expired_rule_decides_nothing_and_the_sweep_removes_it() {
    let (repo, db, id) = fixture().await;
    let past = Utc::now() - Duration::hours(1);
    let future = Utc::now() + Duration::hours(1);
    repo.apply_entity_changes(&EntityChanges {
        entity_upserts: vec![entity(&id)],
        rule_upserts: vec![
            rule(&id, "expired", Some(past)),
            rule(&id, "current", Some(future)),
            rule(&id, "open", None),
        ],
        ..EntityChanges::default()
    })
    .await
    .expect("apply");

    let live: Vec<String> = repo
        .list_rules_for_entity(KIND, &id)
        .await
        .expect("live")
        .into_iter()
        .map(|r| r.rule_value)
        .collect();
    assert_eq!(live, vec!["current".to_owned(), "open".to_owned()]);
    let bulk = repo
        .list_rules_bulk(KIND, std::slice::from_ref(&id))
        .await
        .expect("bulk");
    assert_eq!(bulk[&id].len(), 2);

    assert!(repo.delete_expired_rules().await.expect("sweep") >= 1);
    let remaining = repo
        .list_rule_records(Some(KIND), Some(&id))
        .await
        .expect("records");
    assert_eq!(remaining.len(), 2, "only the expired row is swept");

    cleanup(&db, &id).await;
}
