//! A child session started by the task tool is confined as its parent is.

use std::sync::Arc;

use serde_json::json;
use systemprompt_engine::environment::ExecutionMode;
use systemprompt_engine::environment::availability::HostPlatform;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::session::{NewSession, ToolState};

use super::{on, policies, request};
use crate::run::support::{
    Scripted, TestGovernor, harness, prompt, text_reply, titled_session, tool_reply, tool_state,
    wait_idle,
};

#[tokio::test]
async fn a_child_session_copies_its_parents_mode_and_placement() {
    let transport = Arc::new(Scripted::with(vec![
        (
            200,
            tool_reply(
                "call_task",
                "task",
                &json!({"description": "look around", "prompt": "Say hi", "agent": "general"}),
            ),
        ),
        (200, text_reply("child done")),
        (200, text_reply("parent done")),
    ]));
    let harness = harness(Arc::new(TestGovernor::default()), transport);
    let policies = policies();
    let start = request(
        &harness.project,
        ExecutionMode::Unrestricted,
        on(HostPlatform::Linux, &policies),
    );
    let parent = harness.engine.start(start).await.unwrap();
    harness
        .engine
        .store()
        .set_title(&parent.id, "test session")
        .unwrap();
    let mut events = harness.engine.subscribe();

    harness
        .engine
        .prompt(prompt(&harness, &parent.id, "Delegate", Delivery::Steer))
        .await
        .unwrap();
    wait_idle(&mut events, &parent.id).await;

    let children = harness.engine.store().child_sessions(&parent.id).unwrap();
    assert_eq!(children.len(), 1);
    let child = &children[0];
    assert_eq!(child.metadata.get("mode"), parent.metadata.get("mode"));
    assert_eq!(child.metadata.get("mode"), Some(&json!("unrestricted")));
    assert_eq!(
        child.metadata.get("isolation"),
        parent.metadata.get("isolation")
    );
    assert!(child.metadata.get("writes_in").is_none());
}

#[tokio::test]
async fn a_child_of_a_confined_session_without_its_own_record_runs_nothing() {
    let transport = Arc::new(Scripted::with(vec![
        (
            200,
            tool_reply("call_read", "read", &json!({"path": "notes.txt"})),
        ),
        (200, text_reply("child done")),
    ]));
    let harness = harness(Arc::new(TestGovernor::default()), transport);
    let parent = titled_session(&harness).await;
    let store = harness.engine.store();
    let parent = store
        .update_session(&parent, |session| {
            session
                .metadata
                .insert("mode".to_owned(), json!("sandboxed"));
        })
        .unwrap();
    let mut new = NewSession::new(parent.project_id.clone(), harness.project.clone());
    new.parent_id = Some(parent.id.clone());
    new.title = "child".to_owned();
    let child = store.create_session(new).unwrap();
    let mut events = harness.engine.subscribe();

    harness
        .engine
        .prompt(prompt(&harness, &child.id, "Read it", Delivery::Steer))
        .await
        .unwrap();
    wait_idle(&mut events, &child.id).await;

    let messages = harness.engine.messages(&child.id).await.unwrap();
    match tool_state(&messages) {
        ToolState::Error { error, .. } => {
            assert!(error.contains("no sandbox record of its own"), "{error}");
        },
        other => panic!("the child's read ran unconfined: {other:?}"),
    }
}
