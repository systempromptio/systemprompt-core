//! DB-backed tests for [`AccessControlRepository::apply_entity_changes`] and
//! [`AccessControlRepository::delete_entity_if_unruled`].
//!
//! Each test scopes itself to a unique `entity_id` and removes its rows on
//! the way out, so concurrent runs against the shared fixture database never
//! collide.

use systemprompt_database::DbPool;
use systemprompt_governance::authz::{
    Access, AccessControlRepository, EntityChanges, EntityKind, EntityRetirement, EntityUpsert,
    RuleCorrection, RuleType, RuleUpsert, UpsertRuleParams,
};
use systemprompt_test_fixtures::test_db_pool;
use uuid::Uuid;

const KIND: EntityKind = EntityKind::Skill;
const SOURCE: &str = "code:test-changes";

async fn fixture() -> (AccessControlRepository, DbPool, String) {
    let db = test_db_pool().await;
    let repo = AccessControlRepository::new(&db);
    (
        repo,
        db,
        format!("authz-changes-{}", Uuid::new_v4().simple()),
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

fn rule<'a>(id: &'a str, value: &'a str, access: Access, why: Option<&'a str>) -> RuleUpsert<'a> {
    RuleUpsert {
        kind: KIND,
        entity_id: id,
        rule_type: RuleType::ROLE,
        rule_value: value,
        access,
        justification: why,
        source: SOURCE,
        valid_until: None,
    }
}

#[tokio::test]
async fn apply_entity_changes_writes_the_whole_set_in_one_go() {
    let (repo, db, id) = fixture().await;

    let first = repo
        .apply_entity_changes(&EntityChanges {
            entity_upserts: vec![EntityUpsert {
                kind: KIND,
                entity_id: &id,
                default_included: true,
                source: SOURCE,
            }],
            rule_upserts: vec![
                rule(&id, "admin", Access::Allow, Some("ops")),
                rule(&id, "guest", Access::Deny, Some("no")),
            ],
            ..EntityChanges::default()
        })
        .await
        .expect("first apply");
    assert_eq!(first.entities_upserted, 1);
    assert_eq!(first.upserted_rule_ids.len(), 2);

    let admin = first.upserted_rule_ids[0].clone();
    let guest = first.upserted_rule_ids[1].clone();
    let second = repo
        .apply_entity_changes(&EntityChanges {
            rule_upserts: vec![rule(&id, "admin", Access::Deny, None)],
            rule_corrections: vec![RuleCorrection {
                rule_id: &guest,
                access: Access::Allow,
                justification: Some("changed"),
                source: SOURCE,
                valid_until: None,
            }],
            justification_clears: vec![guest.clone()],
            ..EntityChanges::default()
        })
        .await
        .expect("second apply");
    assert_eq!(
        second.upserted_rule_ids,
        vec![admin.clone()],
        "upsert lands on the existing row"
    );
    assert_eq!(second.rules_corrected, 1);
    assert_eq!(second.justifications_cleared, 1);

    let rules = repo.list_rules_for_entity(KIND, &id).await.expect("list");
    let admin_row = rules.iter().find(|r| r.id == admin).expect("admin row");
    assert_eq!(admin_row.access, Access::Deny);
    assert_eq!(
        admin_row.justification, None,
        "upsert sets justification exactly"
    );
    let guest_row = rules.iter().find(|r| r.id == guest).expect("guest row");
    assert_eq!(guest_row.access, Access::Allow);
    assert_eq!(
        guest_row.justification, None,
        "clear runs after the correction"
    );

    let third = repo
        .apply_entity_changes(&EntityChanges {
            rule_deletions: vec![admin, guest],
            entity_retirements: vec![EntityRetirement {
                kind: KIND,
                entity_id: &id,
                source: SOURCE,
            }],
            ..EntityChanges::default()
        })
        .await
        .expect("third apply");
    assert_eq!(third.rules_deleted, 2);
    assert_eq!(
        third.entities_retired, 1,
        "retirement sees the deletes of the same transaction"
    );
    assert!(repo.get_entity(KIND, &id).await.expect("get").is_none());

    cleanup(&db, &id).await;
}

#[tokio::test]
async fn apply_entity_changes_never_deletes_a_user_rule() {
    let (repo, db, id) = fixture().await;
    repo.upsert_entity(KIND, &id, false, SOURCE)
        .await
        .expect("entity");
    let user_rule = repo
        .upsert_rule(UpsertRuleParams {
            entity_type: KIND,
            entity_id: &id,
            rule_type: RuleType::USER,
            rule_value: "someone",
            access: Access::Allow,
            justification: None,
            source: SOURCE,
        })
        .await
        .expect("user rule");

    let outcome = repo
        .apply_entity_changes(&EntityChanges {
            rule_deletions: vec![user_rule.id.clone()],
            ..EntityChanges::default()
        })
        .await
        .expect("apply");
    assert_eq!(outcome.rules_deleted, 0);
    assert_eq!(
        repo.list_rules_for_entity(KIND, &id)
            .await
            .expect("list")
            .len(),
        1
    );

    cleanup(&db, &id).await;
}

#[tokio::test]
async fn apply_entity_changes_rolls_back_on_failure() {
    let (repo, db, id) = fixture().await;
    let orphan = format!("{id}-orphan");
    let result = repo
        .apply_entity_changes(&EntityChanges {
            entity_upserts: vec![EntityUpsert {
                kind: KIND,
                entity_id: &id,
                default_included: true,
                source: SOURCE,
            }],
            rule_upserts: vec![rule(&orphan, "admin", Access::Allow, None)],
            ..EntityChanges::default()
        })
        .await;
    assert!(
        result.is_err(),
        "a rule with no catalog entity fails the foreign key"
    );
    assert!(
        repo.get_entity(KIND, &id).await.expect("get").is_none(),
        "the entity upsert before the failure is rolled back"
    );
    cleanup(&db, &id).await;
}

#[tokio::test]
async fn delete_entity_if_unruled_respects_rules_and_source() {
    let (repo, db, id) = fixture().await;
    repo.upsert_entity(KIND, &id, false, SOURCE)
        .await
        .expect("entity");
    repo.upsert_rule(UpsertRuleParams {
        entity_type: KIND,
        entity_id: &id,
        rule_type: RuleType::ROLE,
        rule_value: "admin",
        access: Access::Allow,
        justification: None,
        source: SOURCE,
    })
    .await
    .expect("rule");

    assert!(
        !repo
            .delete_entity_if_unruled(KIND, &id, SOURCE)
            .await
            .expect("ruled")
    );
    cleanup_rules_only(&db, &id).await;
    assert!(
        !repo
            .delete_entity_if_unruled(KIND, &id, "code:somebody-else")
            .await
            .expect("other source")
    );
    assert!(
        repo.delete_entity_if_unruled(KIND, &id, SOURCE)
            .await
            .expect("unruled")
    );
    assert!(repo.get_entity(KIND, &id).await.expect("get").is_none());

    cleanup(&db, &id).await;
}

#[tokio::test]
async fn delete_entity_if_unruled_leaves_an_administrator_written_row() {
    let (repo, db, id) = fixture().await;
    repo.upsert_entity(KIND, &id, true, "console:admin-user")
        .await
        .expect("console entity");

    assert!(
        !repo
            .delete_entity_if_unruled(KIND, &id, SOURCE)
            .await
            .expect("console row")
    );
    let row = repo
        .get_entity(KIND, &id)
        .await
        .expect("get")
        .expect("the console row survives a sync retirement");
    assert!(row.default_included);
    assert_eq!(row.source, "console:admin-user");

    cleanup(&db, &id).await;
}

#[tokio::test]
async fn delete_entity_if_unruled_deletes_only_the_named_entity() {
    let (repo, db, id) = fixture().await;
    let sibling = format!("{id}-sibling");
    repo.upsert_entity(KIND, &id, true, SOURCE)
        .await
        .expect("entity");
    repo.upsert_entity(KIND, &sibling, true, SOURCE)
        .await
        .expect("sibling");
    repo.upsert_entity(EntityKind::Agent, &id, true, SOURCE)
        .await
        .expect("same id, other kind");

    assert!(
        repo.delete_entity_if_unruled(KIND, &id, SOURCE)
            .await
            .expect("named entity")
    );
    assert!(repo.get_entity(KIND, &id).await.expect("get").is_none());
    assert!(
        repo.get_entity(KIND, &sibling)
            .await
            .expect("get")
            .is_some()
    );
    assert!(
        repo.get_entity(EntityKind::Agent, &id)
            .await
            .expect("get")
            .is_some()
    );

    let removed = repo
        .delete_entity_if_unruled(EntityKind::Agent, &id, SOURCE)
        .await
        .expect("cleanup other kind");
    assert!(removed, "the same id under another kind is its own row");
    cleanup(&db, &sibling).await;
    cleanup(&db, &id).await;
}

async fn cleanup_rules_only(db: &DbPool, entity_id: &str) {
    sqlx::query("DELETE FROM access_control_rules WHERE entity_type = $1 AND entity_id = $2")
        .bind(KIND.as_str())
        .bind(entity_id)
        .execute(&*db.write_pool())
        .await
        .expect("delete rules");
}
