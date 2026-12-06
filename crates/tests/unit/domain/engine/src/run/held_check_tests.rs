//! A call held with its tool's own input is judged by that tool before its
//! owner is asked.
//!
//! A refusal ends the call with the tool's refusal and no ask, and an input
//! the tool passes is asked about as before.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt_engine::run::{EngineExtension, ExtensionMetadata, ExtensionTool, Reply};
use systemprompt_engine::tools::{Tool, ToolContext, ToolError, ToolOutput};
use systemprompt_identifiers::ExtensionId;
use systemprompt_identifiers::engine::SessionId;
use systemprompt_models::session::ToolState;
use systemprompt_models::session::run::Delivery;
use systemprompt_models::sessions::{DriveWrite, HeldTarget};

use crate::run::support::{
    Scripted, TestGovernor, harness_extended, prompt, text_reply, titled_session, tool_reply,
    tool_state, wait_idle_answering,
};

const TOOL: &str = "drive_rename";
const REFUSAL: &str = "the instance refuses this rename";

struct Held {
    refuse: bool,
    checked: AtomicU32,
    ran: AtomicU32,
}

#[async_trait]
impl Tool for Held {
    fn name(&self) -> &str {
        TOOL
    }

    fn description(&self) -> String {
        "Renames.".to_owned()
    }

    fn schema(&self) -> Value {
        json!({"type": "object", "properties": {"name": {"type": "string"}}})
    }

    fn held_target(&self) -> Option<HeldTarget> {
        DriveWrite::target_named(TOOL)
    }

    fn held_input(&self, input: &Value, _session: &SessionId) -> Option<Value> {
        Some(json!({"op": "rename", "document_id": "doc-1", "name": input["name"]}))
    }

    async fn check_held(&self, held: &Value) -> Result<(), ToolError> {
        self.checked.fetch_add(1, Ordering::SeqCst);
        assert_eq!(held["op"], "rename");
        if self.refuse {
            Err(ToolError::failed(REFUSAL))
        } else {
            Ok(())
        }
    }

    async fn run(&self, _input: Value, _ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        self.ran.fetch_add(1, Ordering::SeqCst);
        Ok(ToolOutput::new("rename", "renamed"))
    }
}

struct Offering(Arc<Held>);

impl EngineExtension for Offering {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(ExtensionId::try_new("held-check").unwrap(), "held check")
            .mark_required()
    }

    fn tools(&self) -> Vec<ExtensionTool> {
        let tool: Arc<dyn Tool> = Arc::<Held>::clone(&self.0);
        vec![ExtensionTool::gated(tool, TOOL)]
    }
}

async fn run_held(refuse: bool) -> (Arc<Held>, usize, ToolState) {
    let tool = Arc::new(Held {
        refuse,
        checked: AtomicU32::new(0),
        ran: AtomicU32::new(0),
    });
    let transport = Arc::new(Scripted::with(vec![
        (200, tool_reply("call_1", TOOL, &json!({"name": "Plan"}))),
        (200, text_reply("Done.")),
    ]));
    let settings = r#"{"permission": {"drive_rename": "ask"}}"#;
    let extensions: Vec<Arc<dyn EngineExtension>> = vec![Arc::new(Offering(Arc::clone(&tool)))];
    let harness = harness_extended(
        Arc::new(TestGovernor::default()),
        transport,
        Some(settings),
        extensions,
    );
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();
    harness
        .engine
        .prompt(prompt(&harness, &id, "Rename it", Delivery::Steer))
        .await
        .unwrap();
    let asked = wait_idle_answering(&mut events, &id, |ask| {
        assert!(harness.engine.reply_permission(&ask.id, Reply::Once));
    })
    .await;
    let messages = harness.engine.messages(&id).await.unwrap();
    let state = tool_state(&messages);
    harness.engine.shutdown().await;
    (tool, asked, state)
}

#[tokio::test]
async fn a_held_input_its_tool_refuses_is_never_asked_about() {
    let (tool, asked, state) = run_held(true).await;
    assert_eq!(asked, 0);
    assert_eq!(tool.checked.load(Ordering::SeqCst), 1);
    assert_eq!(tool.ran.load(Ordering::SeqCst), 0);
    match state {
        ToolState::Error { error, .. } => assert!(error.contains(REFUSAL), "{error}"),
        other => panic!("expected the tool's refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_held_input_its_tool_passes_is_asked_about_and_runs() {
    let (tool, asked, state) = run_held(false).await;
    assert_eq!(asked, 1);
    assert_eq!(tool.checked.load(Ordering::SeqCst), 1);
    assert_eq!(tool.ran.load(Ordering::SeqCst), 1);
    assert!(matches!(state, ToolState::Completed { .. }), "{state:?}");
}
