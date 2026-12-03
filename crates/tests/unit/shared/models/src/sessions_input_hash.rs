//! An allow is bound to the hash of its input: the hash ignores key order but
//! not values, and every record and command written before it carried one
//! still reads.

use serde_json::json;
use systemprompt_identifiers::engine::{IdClock, PermissionId};
use systemprompt_models::sessions::{
    ApprovalDecisionRequest, ApprovalOutcome, ControlEnvelope, DeviceControl, RemoteReply,
    RemoteRoleControl, input_hash,
};

#[test]
fn the_input_hash_ignores_key_order_but_not_values() {
    let input = json!({"command": "ls", "workdir": "/srv", "flags": ["-l", {"b": 1, "a": 2}]});
    let reordered = json!({"flags": ["-l", {"a": 2, "b": 1}], "workdir": "/srv", "command": "ls"});
    let other =
        json!({"command": "rm -rf /", "workdir": "/srv", "flags": ["-l", {"b": 1, "a": 2}]});
    assert_eq!(input_hash(&input), input_hash(&reordered));
    assert_ne!(input_hash(&input), input_hash(&other));
    assert_eq!(input_hash(&input).len(), 64);
}

#[test]
fn a_recorded_decision_written_without_a_hash_reads_with_none() {
    let envelope: ControlEnvelope = serde_json::from_value(json!({
        "seq": 3,
        "context_id": "6f1c2d3e-4b5a-4c6d-8e7f-0a1b2c3d4e5f",
        "device_id": "dev-1",
        "command": {"kind": "decided", "call_id": "call-1", "outcome": {"kind": "allowed"}},
        "created_at": "2026-11-28T10:00:00Z",
        "expires_at": "2026-11-28T10:15:00Z"
    }))
    .expect("an old envelope decodes");
    let DeviceControl::Decided(decision) = envelope.command else {
        panic!("not a decision");
    };
    assert_eq!(decision.outcome(), &ApprovalOutcome::Allowed);
    assert_eq!(decision.input_hash(), None);
    let written = serde_json::to_value(&decision).expect("encodes");
    assert!(written.get("input_hash").is_none(), "{written}");
}

#[test]
fn a_role_reply_without_a_hash_still_reads() {
    let id = PermissionId::mint(&IdClock::new());
    let control: RemoteRoleControl = serde_json::from_value(json!({
        "do": "reply",
        "id": id.as_str(),
        "reply": {"type": "once"}
    }))
    .expect("an old reply decodes");
    assert!(matches!(
        control,
        RemoteRoleControl::Reply {
            reply: RemoteReply::Once,
            input_hash: None,
            ..
        }
    ));
}

#[test]
fn a_decision_from_a_client_that_sends_no_hash_still_reads() {
    let request: ApprovalDecisionRequest =
        serde_json::from_value(json!({"decision": {"kind": "allow"}})).expect("decodes");
    assert_eq!(request.input_hash, None);
    let bound: ApprovalDecisionRequest =
        serde_json::from_value(json!({"decision": {"kind": "allow"}, "input_hash": "ab"}))
            .expect("decodes");
    assert_eq!(bound.input_hash.as_deref(), Some("ab"));
}
