//! The phone model of a paired desktop: the `DynWork` golden scenarios
//! replayed over core's transcript types, the grouping rules row by row and
//! the reducer's tolerance.
//!
//! Each fixture under `fixtures/remote_model` is a recorded `DynWork`
//! scenario translated to core: `<name>.events.json` the desktop events,
//! `<name>.golden.json` the `DynWork` golden with its session and message
//! ids mapped to core ids. Error codes are `OpenCode` error types in the
//! golden and core `MessageErrorKind` names here; that is the one field the
//! comparison translates.

use serde_json::Value;
use systemprompt_mobile::{
    PairedApproval, PairedBlock, PairedEvent, PairedModel, PairedReply, PairedRoute, PairedStatus,
    paired_label as label, paired_route as route,
};
use systemprompt_models::session::SessionId;

const SCENARIOS: [(&str, &str, &str); 14] = [
    (
        "abort",
        include_str!("../fixtures/remote_model/abort.events.json"),
        include_str!("../fixtures/remote_model/abort.golden.json"),
    ),
    (
        "compaction",
        include_str!("../fixtures/remote_model/compaction.events.json"),
        include_str!("../fixtures/remote_model/compaction.golden.json"),
    ),
    (
        "edit",
        include_str!("../fixtures/remote_model/edit.events.json"),
        include_str!("../fixtures/remote_model/edit.golden.json"),
    ),
    (
        "error",
        include_str!("../fixtures/remote_model/error.events.json"),
        include_str!("../fixtures/remote_model/error.golden.json"),
    ),
    (
        "permission",
        include_str!("../fixtures/remote_model/permission.events.json"),
        include_str!("../fixtures/remote_model/permission.golden.json"),
    ),
    (
        "plain",
        include_str!("../fixtures/remote_model/plain.events.json"),
        include_str!("../fixtures/remote_model/plain.golden.json"),
    ),
    (
        "question",
        include_str!("../fixtures/remote_model/question.events.json"),
        include_str!("../fixtures/remote_model/question.golden.json"),
    ),
    (
        "reasoning",
        include_str!("../fixtures/remote_model/reasoning.events.json"),
        include_str!("../fixtures/remote_model/reasoning.golden.json"),
    ),
    (
        "retry",
        include_str!("../fixtures/remote_model/retry.events.json"),
        include_str!("../fixtures/remote_model/retry.golden.json"),
    ),
    (
        "shell-background",
        include_str!("../fixtures/remote_model/shell-background.events.json"),
        include_str!("../fixtures/remote_model/shell-background.golden.json"),
    ),
    (
        "subagent-background",
        include_str!("../fixtures/remote_model/subagent-background.events.json"),
        include_str!("../fixtures/remote_model/subagent-background.golden.json"),
    ),
    (
        "subagent-foreground",
        include_str!("../fixtures/remote_model/subagent-foreground.events.json"),
        include_str!("../fixtures/remote_model/subagent-foreground.golden.json"),
    ),
    (
        "todos",
        include_str!("../fixtures/remote_model/todos.events.json"),
        include_str!("../fixtures/remote_model/todos.golden.json"),
    ),
    (
        "tools",
        include_str!("../fixtures/remote_model/tools.events.json"),
        include_str!("../fixtures/remote_model/tools.golden.json"),
    ),
];

fn replay(events: &str) -> (PairedModel, Value) {
    let recorded: Value = serde_json::from_str(events).expect("fixture parses");
    let mut model = PairedModel::default();
    for event in recorded["events"].as_array().expect("events") {
        model.apply(serde_json::from_value::<PairedEvent>(event.clone()).expect("event parses"));
    }
    (model, recorded)
}

fn drawn(model: &PairedModel, recorded: &Value) -> Value {
    let id = |value: &Value| SessionId::parse(value.as_str().expect("id")).expect("core id");
    let children: Vec<Value> = recorded["sessions"].as_array().expect("sessions")[1..]
        .iter()
        .map(|child| serde_json::to_value(model.session(&id(child))).expect("serialises"))
        .collect();
    serde_json::json!({
        "sessions": model.sessions(),
        "session": model.session(&id(&recorded["root"])),
        "children": children,
    })
}

// Why: a golden written by JavaScript has one kind of number; compare values,
// not encodings.
fn normal(value: Value) -> Value {
    match value {
        Value::Number(number) => serde_json::json!(number.as_f64()),
        Value::Array(items) => Value::Array(items.into_iter().map(normal).collect()),
        Value::Object(map) => {
            let code = |key: &str, value: Value| match (key, value.as_str()) {
                ("code", Some("provider.invalid-request")) => Value::from("api"),
                _ => value,
            };
            Value::Object(
                map.into_iter()
                    .map(|(key, value)| {
                        let value = code(&key, normal(value));
                        (key, value)
                    })
                    .collect(),
            )
        },
        other => other,
    }
}

#[test]
fn every_dynwork_golden_scenario_draws_the_same_over_core_transcripts() {
    let mut failed = Vec::new();
    for (name, events, golden) in SCENARIOS {
        let (model, recorded) = replay(events);
        let actual = normal(drawn(&model, &recorded));
        let expected = normal(serde_json::from_str(golden).expect("golden parses"));
        if actual != expected {
            failed.push(format!(
                "{name}:\n  expected {expected}\n  actual   {actual}"
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn replaying_a_scenario_twice_changes_nothing() {
    for (name, events, _) in SCENARIOS {
        let (once, recorded) = replay(events);
        let mut twice = once.clone();
        for event in recorded["events"].as_array().expect("events") {
            twice
                .apply(serde_json::from_value::<PairedEvent>(event.clone()).expect("event parses"));
        }
        assert_eq!(drawn(&once, &recorded), drawn(&twice, &recorded), "{name}");
    }
}

#[test]
fn the_rules_route_core_tool_names() {
    assert_eq!(route("edit"), PairedRoute::Diff);
    assert_eq!(route("write"), PairedRoute::Diff);
    assert_eq!(route("patch"), PairedRoute::Diff);
    assert_eq!(route("task"), PairedRoute::Subagent);
    assert_eq!(route("todo"), PairedRoute::Todos);
    assert_eq!(route("question"), PairedRoute::Question);
    assert_eq!(route("shell"), PairedRoute::Tool);
    assert_eq!(route("anything_else"), PairedRoute::Tool);
}

#[test]
fn a_call_label_names_its_first_salient_argument() {
    assert_eq!(
        label(
            "read",
            &serde_json::json!({"path": "a.txt", "pattern": "x"})
        ),
        "read a.txt"
    );
    assert_eq!(
        label(
            "shell",
            &serde_json::json!({"description": "list", "command": "ls"})
        ),
        "shell list"
    );
    assert_eq!(label("fetch", &serde_json::json!({"url": ""})), "fetch");
    assert_eq!(label("glob", &serde_json::json!({})), "glob");
}

#[test]
fn a_permission_reply_before_its_request_is_kept() {
    let (mut model, recorded) = replay(SCENARIOS[4].1);
    let asked: Vec<Value> = recorded["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|event| event["type"] == "permission_asked")
        .cloned()
        .collect();
    let ask = asked.first().expect("the scenario asks once");
    let mut fresh = PairedModel::named("Studio Mac");
    let id = ask["permission"]["id"].clone();
    fresh.apply(
        serde_json::from_value(
            serde_json::json!({"type": "permission_replied", "id": id, "reply": "reject"}),
        )
        .expect("reply"),
    );
    for event in recorded["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|event| event["type"] != "permission_replied")
    {
        fresh.apply(serde_json::from_value(event.clone()).expect("event"));
    }
    let root = SessionId::parse(recorded["root"].as_str().expect("root")).expect("id");
    let tools: Vec<_> = fresh
        .session(&root)
        .expect("session")
        .turns
        .into_iter()
        .flat_map(|turn| turn.blocks)
        .filter_map(|block| match block {
            PairedBlock::ToolGroup { tools, .. } => Some(tools),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(tools[0].approval, Some(PairedApproval::Rejected));
    model.apply(PairedEvent::Reset);
    assert!(model.sessions().is_empty());
    assert_eq!(model.desktop(), "Studio Mac");
    let _ = PairedReply::Once;
}

#[test]
fn a_waiting_permission_marks_the_session_and_blocks_its_turn() {
    let (mut model, recorded) = replay(SCENARIOS[4].1);
    let ask = recorded["events"]
        .as_array()
        .expect("events")
        .iter()
        .find(|event| event["type"] == "permission_asked")
        .expect("asked")
        .clone();
    let mut fresh = PairedModel::default();
    for event in recorded["events"]
        .as_array()
        .expect("events")
        .iter()
        .filter(|event| event["type"] != "permission_replied")
    {
        fresh.apply(serde_json::from_value(event.clone()).expect("event"));
    }
    let root = SessionId::parse(recorded["root"].as_str().expect("root")).expect("id");
    let session = fresh.session(&root).expect("session");
    assert_eq!(session.row.status, PairedStatus::NeedsYou);
    assert!(matches!(
        session.needs.as_slice(),
        [PairedBlock::Permission { tool: Some(_), .. }]
    ));
    model.apply(serde_json::from_value(ask).expect("ask"));
    assert_eq!(
        model.session(&root).expect("session").row.status,
        PairedStatus::Done
    );
}
