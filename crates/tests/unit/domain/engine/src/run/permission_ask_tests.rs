//! A held tool call's `PermissionAsk` reads back from an event written before
//! it carried the tool input: the missing `input` is null, and everything else
//! is as written.
//!
//! An ask for a managed server's tool carries its target; any other ask omits
//! it.

use serde_json::{Value, json};
use systemprompt_engine::run::PermissionAsk;
use systemprompt_engine::store::{CallId, IdClock, SessionId};
use systemprompt_identifiers::engine::PermissionId;
use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_models::sessions::HeldTarget;

fn ask(input: Value) -> PermissionAsk {
    let clock = IdClock::new();
    PermissionAsk {
        id: PermissionId::mint(&clock),
        session: SessionId::mint(&clock),
        call_id: CallId::try_new("call_1").expect("call id"),
        tool: "bash".to_owned(),
        permission: "bash".to_owned(),
        patterns: vec!["ls".to_owned()],
        always: Vec::new(),
        title: "run ls".to_owned(),
        metadata: json!({}),
        input,
        target: None,
    }
}

#[test]
fn an_ask_written_without_its_input_reads_back_with_null_input() {
    let written = ask(json!({"command": "ls"}));
    let mut wire = serde_json::to_value(&written).expect("serialise");
    let removed = wire
        .as_object_mut()
        .and_then(|fields| fields.remove("input"));
    assert_eq!(removed, Some(json!({"command": "ls"})));
    let read: PermissionAsk = serde_json::from_value(wire).expect("an older ask deserialises");
    assert_eq!(read.input, Value::Null);
    assert_eq!(
        read,
        PermissionAsk {
            input: Value::Null,
            ..written
        }
    );
}

#[test]
fn an_ask_names_its_managed_server_and_tool_and_omits_an_absent_target() {
    let untargeted = serde_json::to_value(ask(json!({}))).expect("serialise");
    assert!(untargeted.get("target").is_none());
    let written = PermissionAsk {
        target: Some(HeldTarget {
            server: McpServerId::new("calendar"),
            tool: McpToolName::new("create_event"),
        }),
        ..ask(json!({"title": "standup"}))
    };
    let read: PermissionAsk =
        serde_json::from_value(serde_json::to_value(&written).expect("serialise"))
            .expect("deserialise");
    assert_eq!(read, written);
}

#[test]
fn an_ask_with_its_input_round_trips() {
    let written = ask(json!({"command": "ls"}));
    let read: PermissionAsk =
        serde_json::from_value(serde_json::to_value(&written).expect("serialise"))
            .expect("deserialise");
    assert_eq!(read, written);
}
