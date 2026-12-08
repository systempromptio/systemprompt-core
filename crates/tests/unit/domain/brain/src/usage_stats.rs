//! The usage stats: the share rule, the held-back reasons read back from a
//! receipt's keys, the grouping on the wire, and (against the test
//! database) the given and held totals of one principal's recalls and a
//! principal row labelled with the principal's id.

use std::collections::BTreeMap;

use chrono::{Duration, Utc};
use systemprompt_brain::repository::STATS_ALL;
use systemprompt_brain::service::withheld_counts;
use systemprompt_brain::{BrainRepositories, NewRecall};
use systemprompt_identifiers::{AgentName, BrainFactId, BrainRecallId};
use systemprompt_models::brain::usage_views::share;
use systemprompt_models::brain::views::{BrainStats, StatsBy};
use systemprompt_models::brain::{FactRef, RecallAudit, WithheldReason};
use systemprompt_models::origin::ClientKind;
use systemprompt_test_fixtures::credential::seed_user_row;
use systemprompt_test_fixtures::test_db_pool;
use systemprompt_test_fixtures::user::unique_user_id;

#[test]
fn a_share_of_nothing_is_zero_and_never_above_one() {
    assert!(share(3, 0).abs() < 1e-9);
    assert!((share(1, 4) - 0.25).abs() < 1e-9);
    assert!((share(9, 4) - 1.0).abs() < 1e-9);
}

#[test]
fn held_back_reasons_read_from_their_wire_names_and_unknown_ones_drop() {
    let counts = withheld_counts(vec![
        ("scope".to_owned(), 3),
        ("max_facts".to_owned(), 2),
        ("not_a_reason".to_owned(), 7),
    ]);
    assert_eq!(counts.len(), 2);
    assert_eq!(counts[0].reason, WithheldReason::Scope);
    assert_eq!(counts[0].count, 3);
    assert_eq!(counts[1].reason, WithheldReason::MaxFacts);
}

#[test]
fn the_grouping_is_snake_case_and_day_by_default() {
    assert_eq!(StatsBy::default(), StatsBy::Day);
    let by: StatsBy = serde_json::from_value(serde_json::json!("principal")).expect("by");
    assert_eq!(by, StatsBy::Principal);
    assert!(StatsBy::Topic.groups_facts());
    assert!(!StatsBy::Agent.groups_facts());
}

#[test]
fn a_second_dimension_pairs_a_person_or_agent_with_a_kind_or_topic() {
    assert!(StatsBy::Agent.pairs_with(StatsBy::Topic));
    assert!(StatsBy::Principal.pairs_with(StatsBy::Kind));
    assert!(!StatsBy::Topic.pairs_with(StatsBy::Agent));
    assert!(!StatsBy::Agent.pairs_with(StatsBy::Principal));
    assert!(!StatsBy::Day.pairs_with(StatsBy::Topic));
}

#[test]
fn the_one_dimension_stats_carry_no_cells_on_the_wire() {
    let wire = serde_json::to_value(BrainStats::default()).expect("wire");
    assert!(wire.get("cells").is_none());
    let read: BrainStats = serde_json::from_value(wire).expect("read");
    assert!(read.cells.is_empty());
}

fn audit(facts: usize, held: u32) -> RecallAudit {
    RecallAudit {
        recall_id: BrainRecallId::generate(),
        injected: (0..facts)
            .map(|_| FactRef {
                id: BrainFactId::generate(),
                revision: 1,
            })
            .collect(),
        withheld: BTreeMap::from([(WithheldReason::Scope, held)]),
        tokens: 30,
        as_of: Utc::now(),
    }
}

#[tokio::test]
async fn one_principals_recalls_total_their_given_and_held_facts() {
    let pool = test_db_pool().await;
    let repos = BrainRepositories::new(&pool);
    let user = unique_user_id("brain-stats");
    seed_user_row(&pool, &user, &format!("{}@example.test", user.as_str()))
        .await
        .expect("user");
    let by_person = NewRecall::builder(user.clone(), ClientKind::ClaudeCode, audit(2, 1)).build();
    let by_agent = NewRecall::builder(user.clone(), ClientKind::ClaudeCode, audit(1, 3))
        .agent(AgentName::new("triage"))
        .build();
    repos
        .recalls
        .record_detached(&by_person)
        .await
        .expect("person");
    repos
        .recalls
        .record_detached(&by_agent)
        .await
        .expect("agent");

    let since = Utc::now() - Duration::days(1);
    let totals = repos
        .recalls
        .list_receipt_stats(STATS_ALL, Some(&user), since)
        .await
        .expect("totals");
    assert_eq!(totals.len(), 1);
    assert_eq!(totals[0].given, 3);
    assert_eq!(totals[0].held, 4);

    let agents = repos
        .recalls
        .list_receipt_stats(StatsBy::Agent.as_str(), Some(&user), since)
        .await
        .expect("agents");
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].key, "triage");
    assert_eq!(agents[0].given, 1);

    let principals = repos
        .recalls
        .list_receipt_stats(StatsBy::Principal.as_str(), Some(&user), since)
        .await
        .expect("principals");
    assert_eq!(principals.len(), 1);
    assert_eq!(principals[0].key, user.as_str());
    assert_eq!(principals[0].label, user.as_str());

    let cells = repos
        .recalls
        .list_cell_stats(StatsBy::Agent, StatsBy::Kind, Some(&user), since)
        .await
        .expect("cells");
    assert!(cells.iter().all(|cell| cell.key == "triage"));

    let withheld = withheld_counts(
        repos
            .recalls
            .list_withheld_since(Some(&user), since)
            .await
            .expect("withheld"),
    );
    assert_eq!(withheld.len(), 1);
    assert_eq!(withheld[0].count, 4);
}
