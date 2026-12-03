//! The governance surface: the person's decisions newest first, narrowed
//! to a session, one decision read by its id; and the instance access a
//! knowledge client is built from.

use chrono::{TimeDelta, Utc};
use systemprompt_client::PhoneClient;
use systemprompt_identifiers::{McpToolName, NativeSessionId};
use systemprompt_mobile::{FeaturePhase, MobileError};
use systemprompt_models::bridge::governance_decisions::{DecisionVerdict, GovernanceDecisionView};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::{app, signed_in};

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
async fn decisions_are_listed_newest_first_and_narrowed_to_a_session() {
    let instance = ScriptedInstance::builder()
        .governance_decision(decision("older", 5))
        .governance_decision(decision("newer", 1))
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let governance = phone.app.governance().unwrap();

    governance.refresh().await.unwrap();
    let all = governance.state();
    governance
        .narrow(Some(NativeSessionId::new("older")))
        .await
        .unwrap();
    let narrowed = governance.state();
    governance.more().await.unwrap();

    assert_eq!(all.phase, FeaturePhase::Content);
    assert_eq!(all.decisions.len(), 2);
    assert_eq!(all.decisions[0].id, "gd_newer");
    assert!(all.exhausted);
    assert_eq!(
        all.decision("gd_older").map(|held| held.verdict),
        Some(DecisionVerdict::Deny)
    );
    assert_eq!(narrowed.session, Some(NativeSessionId::new("older")));
    assert_eq!(narrowed.decisions.len(), 1);
    assert_eq!(governance.state(), narrowed);
}

#[tokio::test]
async fn no_decision_reads_as_empty() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;
    let governance = phone.app.governance().unwrap();

    governance.refresh().await.unwrap();

    assert_eq!(governance.state().phase, FeaturePhase::Empty);
}

#[tokio::test]
async fn the_instance_access_builds_a_client_the_instance_accepts() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;

    let access = phone.app.knowledge().unwrap();
    let client = PhoneClient::new(&access.base_url, access.token.clone()).unwrap();

    assert_eq!(
        access.base_url.trim_end_matches('/'),
        instance.base_url().trim_end_matches('/')
    );
    assert!(client.list_agents().await.is_ok());
    assert!(!format!("{access:?}").contains(access.token.as_str()));
}

#[test]
fn neither_is_handed_out_before_anyone_signs_in() {
    let app = app();

    assert_eq!(app.governance().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(app.knowledge().map(|_| ()), Err(MobileError::NotSignedIn));
}
