//! The brain and the governance decisions through the typed calls: facts
//! listed, read, governed, edited and erased, a fact entered, a proposal
//! decided, a brain the instance disables, and the decisions list narrowed
//! to a session.

use chrono::{TimeDelta, Utc};
use serde_json::{Map, Value, json};
use systemprompt_client::PhoneError;
use systemprompt_identifiers::{FactKindId, McpToolName, NativeSessionId};
use systemprompt_models::brain::client::FactQuery;
use systemprompt_models::brain::{EnteredFact, EnteredStatus, FactScope, FactStatus, SubjectKey};
use systemprompt_models::bridge::governance_decisions::{
    DecisionVerdict, GovernanceDecisionQuery, GovernanceDecisionView,
};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::sign_in;

const STATEMENT: &str = "Deploys freeze on Fridays";

fn entered(statement: &str) -> EnteredFact {
    let mut fields = Map::new();
    fields.insert("statement".to_owned(), Value::String(statement.to_owned()));
    EnteredFact {
        kind: FactKindId::try_new("note").unwrap(),
        subject: SubjectKey::new("team", "platform"),
        fields,
        scope: FactScope::Org,
        topics: Vec::new(),
        status: EnteredStatus::default(),
        observed_at: None,
    }
}

fn decision(session: &str, age_minutes: i64) -> GovernanceDecisionView {
    GovernanceDecisionView {
        id: format!("gd_{session}"),
        session_id: NativeSessionId::new(session),
        tool_name: McpToolName::new("bash"),
        verdict: DecisionVerdict::Deny,
        policy: "blocklist".to_owned(),
        reason: "the command is blocked".to_owned(),
        trace_id: None,
        decided_at: Utc::now() - TimeDelta::minutes(age_minutes),
    }
}

#[tokio::test]
async fn a_fact_is_listed_read_governed_edited_and_erased() {
    let instance = ScriptedInstance::builder()
        .brain_fact(entered(STATEMENT))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let page = client.list_facts(&FactQuery::default()).await.unwrap();
    assert_eq!(page.facts.len(), 1);
    assert_eq!(page.next, None);
    let id = page.facts[0].id.clone();
    assert_eq!(client.read_fact(&id).await.unwrap().statement, STATEMENT);
    assert_eq!(client.fact_timeline(&id).await.unwrap().len(), 1);
    assert_eq!(client.fact_why(&id).await.unwrap().fact.id, id);

    let confirmed = client.confirm_fact(&id).await.unwrap();
    assert_eq!(confirmed.status, FactStatus::Confirmed);
    client.pin_fact(&id).await.unwrap();
    assert!(instance.brain_facts()[0].pinned);
    let proposed = FactQuery {
        statuses: vec![FactStatus::Proposed],
        ..FactQuery::default()
    };
    assert!(client.list_facts(&proposed).await.unwrap().facts.is_empty());

    let mut fields = Map::new();
    fields.insert("owner".to_owned(), json!("platform"));
    let edited = client.edit_fact_fields(&id, fields).await.unwrap();
    assert_eq!(edited.fields["owner"], "platform");

    client.erase_fact(&id).await.unwrap();
    assert!(instance.brain_facts().is_empty());
    let gone = client.read_fact(&id).await.unwrap_err();
    assert!(
        matches!(&gone, PhoneError::NotFound(refusal) if refusal.error_key.as_deref() == Some("fact_not_found")),
        "{gone:?}"
    );
}

#[tokio::test]
async fn the_fact_listing_is_paged_by_its_cursor() {
    let instance = ScriptedInstance::builder()
        .brain_fact(entered("first"))
        .brain_fact(entered("second"))
        .brain_fact(entered("third"))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let first = client
        .list_facts(&FactQuery {
            limit: Some(2),
            ..FactQuery::default()
        })
        .await
        .unwrap();
    let rest = client
        .list_facts(&FactQuery {
            limit: Some(2),
            after: first.next.clone(),
            ..FactQuery::default()
        })
        .await
        .unwrap();

    assert_eq!(first.facts.len(), 2);
    assert!(first.next.is_some());
    assert_eq!(rest.facts.len(), 1);
    assert_eq!(rest.facts[0].statement, "third");
    assert_eq!(rest.next, None);
}

#[tokio::test]
async fn a_fact_is_entered_and_a_proposal_is_decided_once() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (client, _token) = sign_in(&instance).await;

    client.enter_fact(&entered(STATEMENT)).await.unwrap();
    assert_eq!(instance.brain_facts().len(), 1);
    let disputed = instance.brain_facts()[0].id.clone();
    client
        .dispute_fact(&disputed, "it moved to Thursdays")
        .await
        .unwrap();
    assert_eq!(instance.brain_facts()[0].status, FactStatus::Disputed);

    let proposal = instance.propose("Merge two facts");
    assert_eq!(client.list_brain_proposals().await.unwrap().len(), 1);
    client.approve_brain_proposal(&proposal.id).await.unwrap();
    assert!(client.list_brain_proposals().await.unwrap().is_empty());
    let again = client
        .reject_brain_proposal(&proposal.id)
        .await
        .unwrap_err();
    assert!(matches!(again, PhoneError::Protocol(_)), "{again:?}");
}

#[tokio::test]
async fn a_brain_the_instance_disables_answers_not_found_with_its_key() {
    let instance = ScriptedInstance::builder()
        .brain_disabled()
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let refused = client.list_facts(&FactQuery::default()).await.unwrap_err();

    assert!(
        matches!(&refused, PhoneError::NotFound(refusal) if refusal.error_key.as_deref() == Some("brain_disabled")),
        "{refused:?}"
    );
}

#[tokio::test]
async fn governance_decisions_are_listed_newest_first_and_narrowed_to_a_session() {
    let instance = ScriptedInstance::builder()
        .governance_decision(decision("older", 5))
        .governance_decision(decision("newer", 1))
        .start()
        .await
        .unwrap();
    let (client, _token) = sign_in(&instance).await;

    let all = client
        .governance_decisions(&GovernanceDecisionQuery::default())
        .await
        .unwrap();
    let narrowed = client
        .governance_decisions(&GovernanceDecisionQuery {
            session_id: Some(NativeSessionId::new("older")),
            ..GovernanceDecisionQuery::default()
        })
        .await
        .unwrap();

    assert_eq!(all.decisions.len(), 2);
    assert_eq!(all.decisions[0].id, "gd_newer");
    assert_eq!(narrowed.decisions.len(), 1);
    assert_eq!(narrowed.decisions[0].verdict, DecisionVerdict::Deny);
}
