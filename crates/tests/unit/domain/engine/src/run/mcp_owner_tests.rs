use std::sync::Arc;

use serde_json::json;
use systemprompt_engine::run::Reply;
use systemprompt_models::session::ToolState;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::sessions::{APPROVAL_REQUIRED, HELD_CALL_META_KEY};

use crate::mcp::support::http::{HttpServer, Response, mcp_reply, tools};
use crate::run::support::{
    Scripted, TestGovernor, harness_with, prompt, text_reply, titled_session, tool_reply,
    tool_state, wait_idle_answering,
};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_its_server_refuses_until_allowed_is_put_to_the_owner_and_sent_again() {
    let listed = tools(&["write"]);
    let server = HttpServer::start(move |request| {
        let body = request.body.clone().unwrap_or_default();
        let held = body["params"]["_meta"].get(HELD_CALL_META_KEY).is_some();
        if request.rpc_method() == Some("tools/call") && !held {
            return Response::json(&json!({
                "jsonrpc": "2.0",
                "id": body["id"],
                "error": {
                    "code": -32001,
                    "message": "this call needs its owner's approval",
                    "data": { "reason": APPROVAL_REQUIRED }
                }
            }));
        }
        mcp_reply(request, &listed)
    })
    .await;
    let settings = json!({
        "mcp": {"owned": {"type": "remote", "url": server.url("/mcp")}}
    })
    .to_string();
    let transport = Arc::new(Scripted::with(vec![
        (200, tool_reply("call_1", "owned_write", &json!({}))),
        (200, text_reply("Done.")),
    ]));
    let harness = harness_with(
        Arc::new(TestGovernor::default()),
        Arc::clone(&transport),
        Some(&settings),
    );
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();
    harness
        .engine
        .prompt(prompt(&harness, &id, "Write it", Delivery::Steer))
        .await
        .unwrap();
    let asked = wait_idle_answering(&mut events, &id, |ask| {
        assert!(harness.engine.reply_permission(&ask.id, Reply::Once));
    })
    .await;

    assert_eq!(asked, 1, "the owner is asked once");
    assert_eq!(server.rpc_count("/mcp", "tools/call"), 2);
    let retried = server
        .last_rpc("/mcp", "tools/call")
        .expect("a second call");
    let retried_body = retried.body.expect("body");
    assert!(
        retried_body["params"]["_meta"]
            .get(HELD_CALL_META_KEY)
            .is_some(),
        "the second call names the held call: {retried_body}"
    );
    let messages = harness.engine.messages(&id).await.unwrap();
    assert!(matches!(tool_state(&messages), ToolState::Completed { .. }));
    harness.engine.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_its_server_answers_pending_is_put_to_the_person_with_the_held_call() {
    let listed = tools(&["write"]);
    let server = HttpServer::start(move |request| {
        let body = request.body.clone().unwrap_or_default();
        let held = body["params"]["_meta"].get(HELD_CALL_META_KEY).is_some();
        if request.rpc_method() == Some("tools/call") && !held {
            return Response::json(&json!({
                "jsonrpc": "2.0",
                "id": body["id"],
                "error": {
                    "code": -32002,
                    "message": "this call has not run: it waits for approval",
                    "data": { "reason": "approval_pending", "call_id": "held_1" }
                }
            }));
        }
        mcp_reply(request, &listed)
    })
    .await;
    let settings = json!({
        "mcp": {"owned": {"type": "remote", "url": server.url("/mcp")}}
    })
    .to_string();
    let transport = Arc::new(Scripted::with(vec![
        (200, tool_reply("call_1", "owned_write", &json!({}))),
        (200, text_reply("Done.")),
    ]));
    let harness = harness_with(
        Arc::new(TestGovernor::default()),
        Arc::clone(&transport),
        Some(&settings),
    );
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();
    harness
        .engine
        .prompt(prompt(&harness, &id, "Write it", Delivery::Steer))
        .await
        .unwrap();
    let asked = wait_idle_answering(&mut events, &id, |ask| {
        assert_eq!(
            ask.metadata
                .get(HELD_CALL_META_KEY)
                .and_then(|v| v.as_str()),
            Some("held_1"),
            "the request names the instance's held call"
        );
        assert!(harness.engine.reply_permission(&ask.id, Reply::Once));
    })
    .await;

    assert_eq!(asked, 1, "the person is asked once");
    assert_eq!(server.rpc_count("/mcp", "tools/call"), 2);
    let messages = harness.engine.messages(&id).await.unwrap();
    assert!(matches!(tool_state(&messages), ToolState::Completed { .. }));
    harness.engine.shutdown().await;
}
