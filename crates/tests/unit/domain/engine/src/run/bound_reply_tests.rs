//! An allow bound to the hash of an input applies only to a held call with
//! that input: one for other input is refused and the call stays held.

use std::sync::Arc;

use serde_json::json;
use systemprompt_engine::run::Reply;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::sessions::input_hash;

use crate::run::support::{
    Scripted, TestGovernor, harness_with, prompt, text_reply, titled_session, tool_reply,
    wait_idle_answering,
};

#[tokio::test]
async fn an_allow_for_other_input_is_refused_and_one_for_its_input_applies() {
    let governor = Arc::new(TestGovernor::default());
    let transport = Arc::new(Scripted::with(vec![
        (
            200,
            tool_reply("call_1", "read", &json!({"path": "notes.txt"})),
        ),
        (200, text_reply("Done.")),
    ]));
    let settings = r#"{"permission": {"read": "ask"}}"#;
    let harness = harness_with(governor, Arc::clone(&transport), Some(settings));
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();

    harness
        .engine
        .prompt(prompt(&harness, &id, "Read the notes", Delivery::Steer))
        .await
        .unwrap();
    let asked = wait_idle_answering(&mut events, &id, |ask| {
        let other = input_hash(&json!({"path": "/etc/shadow"}));
        assert!(
            !harness
                .engine
                .reply_bound_permission(&ask.id, Reply::Once, &other)
        );
        assert_eq!(harness.engine.pending_permissions().len(), 1);
        assert!(harness.engine.reply_bound_permission(
            &ask.id,
            Reply::Once,
            &input_hash(&ask.input)
        ));
    })
    .await;
    assert_eq!(asked, 1);
    assert!(harness.engine.pending_permissions().is_empty());
    assert_eq!(transport.requests().len(), 2);
    harness.engine.shutdown().await;
}

#[tokio::test]
async fn a_rejection_applies_whatever_hash_it_names() {
    let governor = Arc::new(TestGovernor::default());
    let transport = Arc::new(Scripted::with(vec![(
        200,
        tool_reply("call_1", "read", &json!({"path": "notes.txt"})),
    )]));
    let settings = r#"{"permission": {"read": "ask"}}"#;
    let harness = harness_with(governor, Arc::clone(&transport), Some(settings));
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();

    harness
        .engine
        .prompt(prompt(&harness, &id, "Read the notes", Delivery::Steer))
        .await
        .unwrap();
    let asked = wait_idle_answering(&mut events, &id, |ask| {
        assert!(harness.engine.reply_bound_permission(
            &ask.id,
            Reply::Reject { feedback: None },
            "not-a-hash"
        ));
    })
    .await;
    assert_eq!(asked, 1);
    assert_eq!(transport.requests().len(), 1);
    harness.engine.shutdown().await;
}
