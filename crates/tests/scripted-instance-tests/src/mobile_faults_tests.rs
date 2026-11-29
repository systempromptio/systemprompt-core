//! The scripted failures a phone tests against: a decision refused by
//! policy, a decision whose connection drops, and a stream reconnect the
//! instance holds open.

use std::time::{Duration, Instant};

use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use systemprompt_models::ApiPaths;
use systemprompt_models::agui::AgUiEventBuilder;
use systemprompt_models::sessions::{
    APPROVAL_POLICY_DENIED, ExecutionMode, PendingApprovals, SessionState, TurnIndex,
};
use systemprompt_scripted_instance::{ApprovalScript, ScriptedInstance, SessionScript};

use crate::mobile_fixture::{Phone, approval, route, summary};

#[tokio::test]
async fn a_call_refused_by_policy_answers_an_allow_with_its_key_and_records_a_deny() {
    let view = approval(10);
    let call = view.call_id.as_str().to_owned();
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::refused_by_policy(view.clone()))
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let decision = route(ApiPaths::APPROVAL_DECISION_ROUTE, "call_id", &call);

    let listed: PendingApprovals = phone
        .call(Method::GET, ApiPaths::APPROVALS)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let allow = phone
        .call(Method::POST, &decision)
        .json(&json!({ "decision": { "kind": "allow" } }))
        .send()
        .await
        .unwrap();
    let status = allow.status();
    let body: Value = allow.json().await.unwrap();
    let deny = phone
        .call(Method::POST, &decision)
        .json(&json!({ "decision": { "kind": "deny" } }))
        .send()
        .await
        .unwrap();

    assert_eq!(listed.approvals, vec![view]);
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error_key"], APPROVAL_POLICY_DENIED);
    assert_eq!(deny.status(), StatusCode::OK);
    assert_eq!(instance.decisions().len(), 2);
}

#[tokio::test]
async fn a_call_scripted_to_drop_breaks_the_decision_mid_answer() {
    let view = approval(10);
    let call = view.call_id.as_str().to_owned();
    let instance = ScriptedInstance::builder()
        .approval(ApprovalScript::decision_drops(view))
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;

    let answer = phone
        .call(
            Method::POST,
            &route(ApiPaths::APPROVAL_DECISION_ROUTE, "call_id", &call),
        )
        .json(&json!({ "decision": { "kind": "allow" } }))
        .send()
        .await;
    let broken = match answer {
        Ok(response) => response.bytes().await.is_err(),
        Err(_dropped) => true,
    };

    assert!(broken, "the connection breaks before a whole answer");
    assert_eq!(instance.decisions().len(), 1);
}

#[tokio::test]
async fn a_reconnect_after_a_drop_is_held_for_the_scripted_delay() {
    let held = summary(ExecutionMode::Remote, SessionState::Running, 1);
    let context = held.context_id.as_str().to_owned();
    let script = SessionScript::new(held)
        .event(TurnIndex(0), AgUiEventBuilder::step_started("plan"))
        .event(TurnIndex(0), AgUiEventBuilder::step_started("edit"))
        .drop_after(1)
        .reconnect_delay_ms(400);
    let instance = ScriptedInstance::builder()
        .session(script)
        .start()
        .await
        .unwrap();
    let phone = Phone::sign_in(&instance).await;
    let stream = route(ApiPaths::SESSION_STREAM_ROUTE, "context_id", &context);
    let read = || async {
        let started = Instant::now();
        let text = phone
            .call(Method::GET, &stream)
            .header("last-event-id", "0")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        (started.elapsed(), text)
    };

    let first = phone.call(Method::GET, &stream).send().await.unwrap();
    let cut = first.text().await.unwrap();
    let (waited, resumed) = read().await;

    assert_eq!(cut.matches("id:").count(), 1);
    assert!(waited >= Duration::from_millis(400), "waited {waited:?}");
    assert_eq!(resumed.matches("id:").count(), 1);
}
