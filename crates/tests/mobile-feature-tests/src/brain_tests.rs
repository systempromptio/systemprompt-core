//! The brain surface: the fact listing, the open fact governed, a fact
//! entered, edited and erased, a proposal decided, and a brain the instance
//! disables.

use std::sync::Arc;

use serde_json::{Map, Value, json};
use systemprompt_harness::client::screen::brain::{
    ActionOutcome, BrainFailure, Decision, DecisionOutcome, FactAction,
};
use systemprompt_identifiers::FactKindId;
use systemprompt_mobile::{BrainAction, BrainState, MobileError, WriteOutcome};
use systemprompt_models::brain::{EnteredFact, EnteredStatus, FactScope, FactStatus, SubjectKey};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::{Seen, app, signed_in};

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

#[tokio::test]
async fn a_fact_is_listed_opened_and_confirmed_and_a_proposal_is_approved() {
    let instance = ScriptedInstance::builder()
        .brain_fact(entered(STATEMENT))
        .brain_proposal("Merge two facts")
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let brain = phone.app.brain().unwrap();
    let seen: Arc<Seen<BrainState>> = Seen::new();
    let sink = Arc::clone(&seen);
    let _watch = brain.watch(move |state| sink.push(state)).await.unwrap();

    brain.act(BrainAction::Refresh).await.unwrap();
    let listed = brain.state();
    let id = listed.listing.facts.ready().unwrap()[0].id.clone();
    assert_eq!(listed.proposals.open_count(), 1);

    brain.act(BrainAction::Open(id.clone())).await.unwrap();
    brain
        .act(BrainAction::Fact {
            action: FactAction::Confirm,
            reason: String::new(),
        })
        .await
        .unwrap();
    let confirmed = brain.state();
    let detail = confirmed.detail.unwrap();
    assert_eq!(
        detail.outcome,
        Some(ActionOutcome::Done(FactAction::Confirm))
    );
    assert_eq!(
        detail.fact.ready().map(|fact| fact.status),
        Some(FactStatus::Confirmed)
    );
    assert_eq!(detail.timeline.ready().map(Vec::len), Some(1));
    assert_eq!(confirmed.listing.selected, Some(id));

    let proposal = confirmed.proposals.open().next().unwrap().id.clone();
    brain
        .act(BrainAction::Decide {
            proposal,
            decision: Decision::Approve,
        })
        .await
        .unwrap();
    let decided = brain.state();
    assert_eq!(
        decided.proposals.outcome,
        Some(DecisionOutcome::Done(Decision::Approve))
    );
    assert_eq!(decided.proposals.open_count(), 0);
    assert!(seen.all().len() > 1, "the change callback saw the changes");
}

#[tokio::test]
async fn a_fact_is_entered_edited_and_erased() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let brain = phone.app.brain().unwrap();

    brain
        .act(BrainAction::Enter(entered(STATEMENT)))
        .await
        .unwrap();
    let state = brain.state();
    assert!(matches!(state.write, Some(WriteOutcome::Entered(_))));
    let id = state.listing.facts.ready().unwrap()[0].id.clone();

    brain.act(BrainAction::Open(id.clone())).await.unwrap();
    let mut fields = Map::new();
    fields.insert("owner".to_owned(), json!("platform"));
    brain.act(BrainAction::EditFields(fields)).await.unwrap();
    assert_eq!(brain.state().write, Some(WriteOutcome::Edited(id.clone())));
    assert_eq!(instance.brain_facts()[0].fields["owner"], "platform");

    brain.act(BrainAction::Erase).await.unwrap();
    let erased = brain.state();
    assert_eq!(erased.write, Some(WriteOutcome::Erased(id)));
    assert!(erased.detail.is_none());
    assert!(erased.listing.facts.ready().unwrap().is_empty());
    assert!(instance.brain_facts().is_empty());
}

#[tokio::test]
async fn a_brain_the_instance_disables_reports_disabled() {
    let instance = ScriptedInstance::builder()
        .brain_disabled()
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let brain = phone.app.brain().unwrap();

    brain.act(BrainAction::Refresh).await.unwrap();

    let state = brain.state();
    assert_eq!(state.listing.facts.failure(), Some(BrainFailure::Disabled));
    assert_eq!(
        state.proposals.proposals.failure(),
        Some(BrainFailure::Disabled)
    );
}

#[tokio::test]
async fn a_person_who_may_not_list_proposals_sees_an_empty_inbox_asked_once() {
    let instance = ScriptedInstance::builder()
        .brain_proposals_forbidden()
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let brain = phone.app.brain().unwrap();

    brain.act(BrainAction::Refresh).await.unwrap();
    brain.act(BrainAction::Refresh).await.unwrap();

    let state = brain.state();
    assert_eq!(state.proposals.proposals.failure(), None);
    assert_eq!(state.proposals.proposals.ready().map(Vec::len), Some(0));
    assert_eq!(instance.brain_proposal_lists(), 1);
}

#[test]
fn the_brain_is_not_handed_out_before_anyone_signs_in() {
    assert_eq!(app().brain().map(|_| ()), Err(MobileError::NotSignedIn));
}
