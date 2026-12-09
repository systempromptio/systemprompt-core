use std::sync::Arc;
use std::time::Duration;

use systemprompt_models::session::run::Delivery;

use crate::mcp::support::http::{HttpServer, mcp_reply, tools};
use crate::run::support::{
    Scripted, TestGovernor, harness_with, prompt, text_reply, titled_session,
    tool_names as offered, wait_idle,
};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_first_step_waits_for_a_slow_server_and_offers_its_tools() {
    let listed = tools(&["lookup"]);
    let server = HttpServer::start(move |request| {
        if request.rpc_method() == Some("initialize") {
            std::thread::sleep(Duration::from_millis(1500));
        }
        mcp_reply(request, &listed)
    })
    .await;
    let settings = serde_json::json!({
        "mcp": {"slow": {"type": "remote", "url": server.url("/mcp")}}
    })
    .to_string();
    let transport = Arc::new(Scripted::with(vec![(200, text_reply("Fine."))]));
    let harness = harness_with(
        Arc::new(TestGovernor::default()),
        Arc::clone(&transport),
        Some(&settings),
    );
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();

    harness
        .engine
        .prompt(prompt(&harness, &id, "Look it up", Delivery::Steer))
        .await
        .unwrap();
    wait_idle(&mut events, &id).await;

    let tools = offered(&transport.requests()[0]);
    assert!(
        tools.iter().any(|tool| tool == "slow_lookup"),
        "the first call carries the slow server's tools: {tools:?}"
    );
    harness.engine.shutdown().await;
}
