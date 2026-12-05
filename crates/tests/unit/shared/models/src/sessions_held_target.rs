//! A held call's managed MCP target: well formed only when no other target
//! can share its governed name, and shown to the owner as two fields.

use serde_json::json;
use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_models::sessions::{ApprovalView, HeldTarget};

fn target(server: &str, tool: &str) -> HeldTarget {
    HeldTarget {
        server: McpServerId::new(server),
        tool: McpToolName::new(tool),
    }
}

#[test]
fn a_target_is_well_formed_only_when_its_governed_name_is_its_own() {
    for (server, tool) in [
        ("calendar", "create_event"),
        ("my-server", "get.file-v2"),
        ("a", "b"),
    ] {
        assert!(target(server, tool).is_well_formed(), "{server}/{tool}");
    }
    assert_eq!(
        target("a", "b__c").governed_name(),
        target("a__b", "c").governed_name()
    );
    assert_eq!(
        target("a_", "b").governed_name(),
        target("a", "_b").governed_name()
    );
    for (server, tool) in [
        ("a", "b__c"),
        ("a__b", "c"),
        ("a_", "b"),
        ("a", "_b"),
        ("_a", "b"),
        ("a", "b_"),
        ("a b", "c"),
        ("a", "b/c"),
        ("caf\u{e9}", "b"),
    ] {
        assert!(
            !target(server, tool).is_well_formed(),
            "{server:?}/{tool:?}"
        );
    }
    assert!(target("a", &"x".repeat(128)).is_well_formed());
    assert!(!target("a", &"x".repeat(129)).is_well_formed());
}

#[test]
fn an_approval_names_its_server_and_tool_as_two_fields() {
    let held = json!({
        "call_id": "call-1",
        "context_id": "9f0c8a3e-6a8e-4c34-9a77-1d3c4f6a2b10",
        "agent": "developer_agent",
        "mode": "remote",
        "provenance": {"kind": "instance"},
        "tool": "mcp__calendar__create_event",
        "target": {"server": "calendar", "tool": "create_event"},
        "summary": "standup",
        "input_hash": "",
        "session_allow": true,
        "requested_at": "2026-11-28T10:00:00Z",
        "expires_at": "2026-11-28T10:15:00Z"
    });
    let view: ApprovalView = serde_json::from_value(held.clone()).expect("decodes");
    assert_eq!(view.target, Some(target("calendar", "create_event")));
    assert_eq!(serde_json::to_value(&view).expect("encodes"), held);
    let mut local = held;
    local.as_object_mut().expect("an object").remove("target");
    let view: ApprovalView = serde_json::from_value(local.clone()).expect("decodes");
    assert_eq!(view.target, None);
    assert_eq!(serde_json::to_value(&view).expect("encodes"), local);
}
