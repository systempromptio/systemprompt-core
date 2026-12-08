//! DB-backed: a recall an agent asked for records the agent's name, and the
//! receipt listing and the one receipt return it as `agent`; a person's
//! recall returns none.

use std::collections::BTreeMap;

use chrono::Utc;
use systemprompt_brain::{BrainRepositories, NewRecall};
use systemprompt_identifiers::{AgentName, BrainRecallId};
use systemprompt_models::brain::RecallAudit;
use systemprompt_models::brain::views::RecallSummary;
use systemprompt_models::origin::ClientKind;
use systemprompt_test_fixtures::credential::seed_user_row;
use systemprompt_test_fixtures::test_db_pool;
use systemprompt_test_fixtures::user::unique_user_id;

fn audit() -> RecallAudit {
    RecallAudit {
        recall_id: BrainRecallId::generate(),
        injected: Vec::new(),
        withheld: BTreeMap::new(),
        tokens: 0,
        as_of: Utc::now(),
    }
}

#[test]
fn the_actor_kind_follows_the_agent() {
    let user = unique_user_id("brain-agent-kind");
    let person = NewRecall::builder(user.clone(), ClientKind::ClaudeCode, audit()).build();
    assert_eq!(person.actor_kind(), "human");
    let agent = NewRecall::builder(user, ClientKind::ClaudeCode, audit())
        .agent(AgentName::new("triage"))
        .build();
    assert_eq!(agent.actor_kind(), "agent");
}

#[test]
fn a_summary_without_agent_reads_as_a_person() {
    let json = serde_json::json!({
        "id": BrainRecallId::generate().as_str(),
        "at": Utc::now(),
        "principal_user_id": unique_user_id("brain-agent-wire").as_str(),
        "client": "claude-code",
        "tokens": 0,
        "injected_count": 0,
        "withheld_count": 0,
    });
    let summary: RecallSummary = serde_json::from_value(json).expect("summary");
    assert_eq!(summary.agent, None);
}

#[tokio::test]
async fn the_receipt_names_the_agent_that_asked() {
    let pool = test_db_pool().await;
    let repos = BrainRepositories::new(&pool);
    let user = unique_user_id("brain-recall-agent");
    seed_user_row(&pool, &user, &format!("{}@example.test", user.as_str()))
        .await
        .expect("user");

    let by_agent = NewRecall::builder(user.clone(), ClientKind::ClaudeCode, audit())
        .agent(AgentName::new("triage"))
        .skipped("no_facts")
        .build();
    let by_person = NewRecall::builder(user.clone(), ClientKind::ClaudeCode, audit())
        .skipped("no_facts")
        .build();
    let agent_id = repos
        .recalls
        .record_detached(&by_agent)
        .await
        .expect("agent");
    let person_id = repos
        .recalls
        .record_detached(&by_person)
        .await
        .expect("person");

    let page = repos
        .recalls
        .list_page(Some(&user), None, 10)
        .await
        .expect("page");
    let agent_of = |id: &BrainRecallId| {
        page.iter()
            .find(|summary| &summary.id == id)
            .map(|summary| summary.agent.clone())
    };
    assert_eq!(agent_of(&agent_id), Some(Some(AgentName::new("triage"))));
    assert_eq!(agent_of(&person_id), Some(None));

    let receipt = repos
        .recalls
        .find_receipt(&agent_id)
        .await
        .expect("read")
        .expect("receipt");
    assert_eq!(receipt.summary.agent, Some(AgentName::new("triage")));
}
