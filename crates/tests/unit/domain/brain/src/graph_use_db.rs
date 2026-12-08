//! The graph's use counts: a node from an older instance reads with no use,
//! and (against the test database) a fact's gifts and citations over the
//! window are counted once per recall, every principal's or one principal's.

use std::collections::BTreeMap;

use chrono::{Duration, Utc};
use systemprompt_brain::{BrainRepositories, NewRecall};
use systemprompt_identifiers::{BrainFactId, BrainRecallId};
use systemprompt_models::brain::views::GraphNode;
use systemprompt_models::brain::{FactRef, RecallAudit};
use systemprompt_models::origin::ClientKind;
use systemprompt_test_fixtures::credential::seed_user_row;
use systemprompt_test_fixtures::test_db_pool;
use systemprompt_test_fixtures::user::unique_user_id;

#[test]
fn a_node_without_use_counts_reads_as_unused() {
    let node: GraphNode = serde_json::from_value(serde_json::json!({
        "subject_kind": "client",
        "subject_id": "acme",
        "fact_count": 2,
        "kinds": [],
        "topics": [],
    }))
    .expect("node");
    assert_eq!(node.given_30d, 0);
    assert_eq!(node.cited_30d, 0);
}

#[tokio::test]
async fn a_facts_gifts_are_counted_over_the_window() {
    let pool = test_db_pool().await;
    let repos = BrainRepositories::new(&pool);
    let user = unique_user_id("brain-graph-use");
    seed_user_row(&pool, &user, &format!("{}@example.test", user.as_str()))
        .await
        .expect("user");
    let fact = BrainFactId::generate();
    for _ in 0..2 {
        let audit = RecallAudit {
            recall_id: BrainRecallId::generate(),
            injected: vec![FactRef {
                id: fact.clone(),
                revision: 1,
            }],
            withheld: BTreeMap::new(),
            tokens: 20,
            as_of: Utc::now(),
        };
        let recall = NewRecall::builder(user.clone(), ClientKind::ClaudeCode, audit).build();
        repos
            .recalls
            .record_detached(&recall)
            .await
            .expect("recall");
    }
    let since = Utc::now() - Duration::days(30);
    let used = repos
        .recalls
        .list_fact_use_since(&[fact.as_str().to_owned()], None, since)
        .await
        .expect("use");
    assert_eq!(used, vec![(fact.as_str().to_owned(), 2, 0)]);
    let own = repos
        .recalls
        .list_fact_use_since(&[fact.as_str().to_owned()], Some(&user), since)
        .await
        .expect("own use");
    assert_eq!(own, vec![(fact.as_str().to_owned(), 2, 0)]);
    let other = unique_user_id("brain-graph-other");
    let theirs = repos
        .recalls
        .list_fact_use_since(&[fact.as_str().to_owned()], Some(&other), since)
        .await
        .expect("other use");
    assert!(theirs.is_empty());
    let none = repos
        .recalls
        .list_fact_use_since(&[], None, since)
        .await
        .expect("empty");
    assert!(none.is_empty());
}
