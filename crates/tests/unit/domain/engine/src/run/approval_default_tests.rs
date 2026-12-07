//! A person's approval default at the engine's permission gate.
//!
//! Under ask every time a call the rules allow is asked about, as a call the
//! rules ask about is, and the Governor still reviews it once the person
//! allowed it; calls the rules ask about or deny are unchanged under either
//! value, and a Governor that says nothing follows the rules.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use serde_json::{Value, json};
use systemprompt_engine::run::{EngineExtension, ExtensionMetadata, ExtensionTool, Reply};
use systemprompt_engine::tools::{Tool, ToolContext, ToolError, ToolOutput};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::session::run::Delivery;
use systemprompt_traits::ApprovalDefault;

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
            ExtensionId::try_new("approval-default").unwrap(),
            "approval default",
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

async fn run(rule: &str, approval_default: ApprovalDefault) -> Outcome {
    let tool = Arc::new(Note::default());
    let governor = Arc::new(TestGovernor {
        approval_default,
        ..TestGovernor::default()
    });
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
    harness
        .engine
        .prompt(prompt(&harness, &id, "Write a note", Delivery::Steer))
        .await
        .unwrap();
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
async fn an_allowed_call_is_asked_about_when_the_person_asks_every_time() {
    let outcome = run("allow", ApprovalDefault::AskEveryTime).await;
    assert_eq!(outcome.asked, 1);
    assert_eq!(outcome.reviewed, 1, "the Governor still reviews the call");
    assert_eq!(outcome.ran, 1);
}

#[tokio::test]
async fn an_allowed_call_runs_unasked_when_the_person_follows_the_rules() {
    let outcome = run("allow", ApprovalDefault::FollowRules).await;
    assert_eq!(outcome.asked, 0);
    assert_eq!(outcome.reviewed, 1);
    assert_eq!(outcome.ran, 1);
}

#[tokio::test]
async fn a_governor_that_names_no_value_follows_the_rules() {
    let outcome = run("allow", ApprovalDefault::default()).await;
    assert_eq!(outcome.asked, 0);
    assert_eq!(outcome.ran, 1);
}

#[tokio::test]
async fn a_call_the_rules_ask_about_is_asked_about_under_either_value() {
    for approval_default in [ApprovalDefault::FollowRules, ApprovalDefault::AskEveryTime] {
        let outcome = run("ask", approval_default).await;
        assert_eq!(outcome.asked, 1, "{approval_default}");
        assert_eq!(outcome.reviewed, 1, "{approval_default}");
        assert_eq!(outcome.ran, 1, "{approval_default}");
    }
}

#[tokio::test]
async fn a_call_the_rules_deny_is_denied_unasked_under_either_value() {
    for approval_default in [ApprovalDefault::FollowRules, ApprovalDefault::AskEveryTime] {
        let outcome = run("deny", approval_default).await;
        assert_eq!(outcome.asked, 0, "{approval_default}");
        assert_eq!(outcome.reviewed, 0, "{approval_default}");
        assert_eq!(outcome.ran, 0, "{approval_default}");
    }
}
