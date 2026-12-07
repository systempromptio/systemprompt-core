//! The projection's step end, sub-task start and refusal events: a step end
//! names the text it ended once, only the task tool starts a sub-task, and
//! only a failed call whose metadata names who refused it is denied.

use serde_json::{Value, json};
use systemprompt_engine::store::{CallId, MessageId, PartId, SessionId};
use systemprompt_harness::command::{RunEvent, SessionProjection};
use systemprompt_models::session::{
    AssistantMessage, FinishReason, JsonMap, Message, Part, PartBody, ToolState, Usage,
};

const SESSION: &str = "ses_00000000000020000000000001";
const CHILD: &str = "ses_00000000000020000000000009";
const MESSAGE: &str = "msg_00000000000020000000000003";
const TEXT_PART: &str = "prt_00000000000020000000000004";
const STEP_PART: &str = "prt_00000000000020000000000005";
const TOOL_PART: &str = "prt_00000000000020000000000006";

fn session_id() -> SessionId {
    SessionId::parse(SESSION).unwrap()
}

fn message_id() -> MessageId {
    MessageId::parse(MESSAGE).unwrap()
}

fn part(id: &str, body: PartBody) -> RunEvent {
    RunEvent::Part {
        part: Box::new(Part {
            id: PartId::parse(id).unwrap(),
            session_id: session_id(),
            message_id: message_id(),
            created_at: 1_700_000_000_001,
            updated_at: 1_700_000_000_002,
            body,
        }),
    }
}

fn reply() -> RunEvent {
    RunEvent::Message {
        message: Box::new(Message::Assistant(AssistantMessage {
            id: message_id(),
            session_id: session_id(),
            parent_id: MessageId::parse("msg_00000000000020000000000007").unwrap(),
            agent: "build".to_owned(),
            model: "model-a".to_owned(),
            system: false,
            error: None,
            usage: Usage::default(),
            finish: None,
            created_at: 1_700_000_000_000,
            completed_at: None,
        })),
    }
}

fn step_finish() -> RunEvent {
    part(
        STEP_PART,
        PartBody::StepFinish {
            reason: FinishReason::Stop,
            usage: Usage {
                input: 12,
                output: 7,
                ..Usage::default()
            },
            snapshot: None,
        },
    )
}

fn metadata(entries: Value) -> JsonMap {
    serde_json::from_value(entries).unwrap()
}

fn completed(tool: &str, entries: Value) -> RunEvent {
    tool_part(
        tool,
        ToolState::Completed {
            input: json!({}),
            output: "done".to_owned(),
            title: "Look into it".to_owned(),
            metadata: metadata(entries),
            attachments: Vec::new(),
            started: 1_700_000_000_003,
            ended: 1_700_000_000_004,
        },
    )
}

fn failed(entries: Value) -> RunEvent {
    tool_part(
        "bash",
        ToolState::Error {
            input: json!({}),
            error: "refused".to_owned(),
            metadata: metadata(entries),
            started: 1_700_000_000_003,
            ended: 1_700_000_000_004,
        },
    )
}

fn tool_part(tool: &str, state: ToolState) -> RunEvent {
    part(
        TOOL_PART,
        PartBody::Tool {
            call_id: CallId::try_new("call-1").unwrap(),
            tool: tool.to_owned(),
            state: Box::new(state),
        },
    )
}

fn customs(projection: &mut SessionProjection, run: &RunEvent) -> Vec<(String, Value)> {
    projection
        .project(run)
        .iter()
        .map(|line| serde_json::to_value(line).unwrap()["event"].clone())
        .filter(|event| event["type"] == "CUSTOM")
        .map(|event| {
            (
                event["name"].as_str().unwrap().to_owned(),
                event["value"].clone(),
            )
        })
        .collect()
}

fn named<'a>(events: &'a [(String, Value)], name: &str) -> Vec<&'a Value> {
    events
        .iter()
        .filter(|(event, _)| event == name)
        .map(|(_, value)| value)
        .collect()
}

#[test]
fn a_step_end_names_the_text_it_ended_with_its_reason_usage_and_model_once() {
    let mut projection = SessionProjection::new();
    projection.project(&reply());
    projection.project(&part(
        TEXT_PART,
        PartBody::Text {
            text: "Hello".to_owned(),
            synthetic: false,
        },
    ));
    let events = customs(&mut projection, &step_finish());
    let finished = named(&events, "step_finished");
    assert_eq!(finished.len(), 1);
    assert_eq!(finished[0]["reason"], "stop");
    assert_eq!(finished[0]["model"], "model-a");
    assert_eq!(finished[0]["usage"]["input"], 12);
    assert_eq!(finished[0]["usage"]["output"], 7);
    assert_eq!(finished[0]["text_message_ids"].as_array().unwrap().len(), 1);
    assert!(named(&customs(&mut projection, &step_finish()), "step_finished").is_empty());
}

#[test]
fn only_the_task_tool_starts_a_subtask_from_its_session_metadata() {
    let mut projection = SessionProjection::new();
    let events = customs(
        &mut projection,
        &completed("task", json!({"session_id": CHILD, "agent": "explore"})),
    );
    let started = named(&events, "subtask_started");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["child_session"], CHILD);
    assert_eq!(started[0]["tool_call_id"], "call-1");
    assert_eq!(started[0]["agent"], "explore");
    assert_eq!(started[0]["description"], "Look into it");

    let mut other = SessionProjection::new();
    let events = customs(&mut other, &completed("bash", json!({"session_id": CHILD})));
    assert!(named(&events, "subtask_started").is_empty());
}

#[test]
fn a_failed_call_naming_who_refused_it_is_denied_and_no_other_is() {
    let mut projection = SessionProjection::new();
    let events = customs(
        &mut projection,
        &failed(json!({"denied": "policy", "reason": "outside the scope"})),
    );
    let denied = named(&events, "tool_denied");
    assert_eq!(denied.len(), 1);
    assert_eq!(denied[0]["tool_call_id"], "call-1");
    assert_eq!(denied[0]["by"], "policy");
    assert_eq!(denied[0]["reason"], "outside the scope");
    assert_eq!(named(&events, "tool_output")[0]["failed"], true);

    let mut plain = SessionProjection::new();
    assert!(named(&customs(&mut plain, &failed(json!({}))), "tool_denied").is_empty());

    let mut done = SessionProjection::new();
    let events = customs(&mut done, &completed("bash", json!({"denied": "policy"})));
    assert!(named(&events, "tool_denied").is_empty());
}
