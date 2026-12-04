//! The artifact tools in a real run: offered to the model, and writing through
//! the engine's store-backed sink, which reports a stale base version.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use serde_json::json;
use systemprompt_engine::llm::{HttpRequest, HttpResponse, Transport, TransportError};
use systemprompt_engine::tools::names;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::session::{ArtifactBody, MessageWithParts, PartBody, ToolState};

use crate::run::support::{
    Scripted, TestGovernor, harness, harness_on, prompt, text_reply, titled_session,
    tool_names as offered, tool_reply, wait_idle,
};

/// A script written once the session exists, so replies can name ids the
/// store minted.
#[derive(Default)]
struct Late {
    script: OnceLock<Scripted>,
}

#[async_trait]
impl Transport for Late {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, TransportError> {
        self.script
            .get_or_init(Scripted::default)
            .send(request)
            .await
    }
}

fn text(markdown: &str) -> ArtifactBody {
    ArtifactBody::Text {
        markdown: markdown.to_owned(),
    }
}

fn tool_states(messages: &[MessageWithParts]) -> Vec<ToolState> {
    messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match &part.body {
            PartBody::Tool { state, .. } => Some((**state).clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn the_artifact_tools_are_offered() {
    let transport = Arc::new(Scripted::with(vec![(200, text_reply("Fine."))]));
    let harness = harness(Arc::new(TestGovernor::default()), Arc::clone(&transport));
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();

    harness
        .engine
        .prompt(prompt(&harness, &id, "Hello", Delivery::Steer))
        .await
        .unwrap();
    wait_idle(&mut events, &id).await;

    let tools = offered(&transport.requests()[0]);
    for tool in [names::ARTIFACT_CREATE, names::ARTIFACT_UPDATE, names::TODO] {
        assert!(
            tools.iter().any(|name| name == tool),
            "{tool} is missing: {tools:?}"
        );
    }
    harness.engine.shutdown().await;
}

#[tokio::test]
async fn the_sink_creates_revises_and_reports_a_stale_version() {
    let transport = Arc::new(Late::default());
    let harness = harness_on(Arc::new(TestGovernor::default()), Arc::clone(&transport));
    let id = titled_session(&harness).await;
    let existing = harness
        .engine
        .store()
        .create_artifact(&id, None, "Plan", text("first"))
        .unwrap();
    let update = |call: &str, version: u32, markdown: &str| {
        tool_reply(
            call,
            names::ARTIFACT_UPDATE,
            &json!({
                "artifact_id": existing.id,
                "base_version": version,
                "body": {"type": "text", "markdown": markdown}
            }),
        )
    };
    let script = Scripted::with(vec![
        (
            200,
            tool_reply(
                "call_1",
                names::ARTIFACT_CREATE,
                &json!({"title": "Notes", "body": {"type": "text", "markdown": "hello"}}),
            ),
        ),
        (200, update("call_2", 1, "second")),
        (200, update("call_3", 1, "late")),
        (200, text_reply("Done.")),
    ]);
    assert!(transport.script.set(script).is_ok());
    let mut events = harness.engine.subscribe();

    harness
        .engine
        .prompt(prompt(&harness, &id, "Write it up", Delivery::Steer))
        .await
        .unwrap();
    wait_idle(&mut events, &id).await;

    let stored = harness.engine.store().artifacts(&id).unwrap();
    assert_eq!(stored.len(), 2, "{stored:?}");
    let created = stored
        .iter()
        .find(|artifact| artifact.title == "Notes")
        .expect("the created artifact");
    assert_eq!(created.version, 1);
    assert!(created.message_id.is_some());
    let revised = harness
        .engine
        .store()
        .get_artifact(&existing.id)
        .unwrap()
        .expect("the revised artifact");
    assert_eq!(revised.version, 2);
    assert_eq!(revised.body, text("second"));

    let messages = harness.engine.messages(&id).await.unwrap();
    let states = tool_states(&messages);
    assert_eq!(states.len(), 3, "{states:?}");
    assert!(
        matches!(states[0], ToolState::Completed { .. }),
        "{:?}",
        states[0]
    );
    assert!(
        matches!(states[1], ToolState::Completed { .. }),
        "{:?}",
        states[1]
    );
    match &states[2] {
        ToolState::Error { error, .. } => {
            assert!(error.contains("version 2"), "{error}");
        },
        other => panic!("the stale update was not refused: {other:?}"),
    }
    harness.engine.shutdown().await;
}
