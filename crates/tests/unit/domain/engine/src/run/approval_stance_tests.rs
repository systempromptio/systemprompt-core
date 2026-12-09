//! A session's approval stance at the engine's permission gate.
//!
//! Under allow a call the rules ask about runs without asking, and the
//! Governor still reviews it; a call the rules deny is denied under either
//! stance, and under ask the rules are followed as written.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt_engine::run::{EngineExtension, ExtensionMetadata, ExtensionTool, Reply};
use systemprompt_engine::tools::{Tool, ToolContext, ToolError, ToolOutput};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::session::run::{ApprovalStance, Delivery};

use crate::run::support::{
    Scripted, TestGovernor, harness_extended, prompt, text_reply, titled_session, tool_reply,
    wait_idle_answering,
};

const TOOL: &str = "note_write";

#[derive(Default)]
struct Note {
    ran: AtomicU32,
}

#[async_trait]
impl Tool for Note {
    fn name(&self) -> &str {
        TOOL
    }

    fn description(&self) -> String {
        "Writes a note.".to_owned()
    }

    fn schema(&self) -> Value {
        json!({"type": "object", "properties": {"text": {"type": "string"}}})
    }

    async fn run(&self, _input: Value, _ctx: &ToolContext) -> Result<ToolOutput, ToolError> {
        self.ran.fetch_add(1, Ordering::SeqCst);
        Ok(ToolOutput::new("note", "written"))
    }
}

struct Offering(Arc<Note>);

impl EngineExtension for Offering {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata::new(
            ExtensionId::try_new("approval-stance").unwrap(),
            "approval stance",
        )
        .mark_required()
    }

    fn tools(&self) -> Vec<ExtensionTool> {
        let tool: Arc<dyn Tool> = Arc::<Note>::clone(&self.0);
        vec![ExtensionTool::gated(tool, TOOL)]
    }
}

struct Outcome {
    asked: usize,
    ran: u32,
    reviewed: usize,
}

async fn run(rule: &str, approval: ApprovalStance) -> Outcome {
    let tool = Arc::new(Note::default());
    let governor = Arc::new(TestGovernor::default());
    let transport = Arc::new(Scripted::with(vec![
        (200, tool_reply("call_1", TOOL, &json!({"text": "hello"}))),
        (200, text_reply("Done.")),
    ]));
    let settings = format!(r#"{{"permission": {{"{TOOL}": "{rule}"}}}}"#);
    let extensions: Vec<Arc<dyn EngineExtension>> = vec![Arc::new(Offering(Arc::clone(&tool)))];
    let harness = harness_extended(
        Arc::<TestGovernor>::clone(&governor),
        transport,
        Some(settings.as_str()),
        extensions,
    );
    let id = titled_session(&harness).await;
    let mut events = harness.engine.subscribe();
    let mut input = prompt(&harness, &id, "Write a note", Delivery::Steer);
    input.approval = Some(approval);
    harness.engine.prompt(input).await.unwrap();
    let asked = wait_idle_answering(&mut events, &id, |ask| {
        assert!(harness.engine.reply_permission(&ask.id, Reply::Once));
    })
    .await;
    harness.engine.shutdown().await;
    let reviewed = governor.tool_calls.lock().len();
    Outcome {
        asked,
        ran: tool.ran.load(Ordering::SeqCst),
        reviewed,
    }
}

#[tokio::test]
async fn a_call_the_rules_ask_about_runs_unasked_when_the_session_allows() {
    let outcome = run("ask", ApprovalStance::Allow).await;
    assert_eq!(outcome.asked, 0);
    assert_eq!(outcome.reviewed, 1, "the Governor still reviews the call");
    assert_eq!(outcome.ran, 1);
}

#[tokio::test]
async fn a_call_the_rules_ask_about_is_asked_about_when_the_session_asks() {
    let outcome = run("ask", ApprovalStance::Ask).await;
    assert_eq!(outcome.asked, 1);
    assert_eq!(outcome.reviewed, 1);
    assert_eq!(outcome.ran, 1);
}

#[tokio::test]
async fn a_call_the_rules_deny_is_denied_when_the_session_allows() {
    let outcome = run("deny", ApprovalStance::Allow).await;
    assert_eq!(outcome.asked, 0);
    assert_eq!(outcome.reviewed, 0);
    assert_eq!(outcome.ran, 0);
}
