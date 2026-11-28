use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use systemprompt_models::sessions::{
    ApprovalDecisionRequest, ApprovalDecisionResponse, ApprovalOutcome, ControlAck,
    ControlEnvelope, ControlSendRequest, CreateScheduleRequest, DecisionRecording, ExecutionMode,
    InstanceModePolicy, ModeAvailability, ModeAvailabilityReport, ModeUnavailable, PublishAck,
    PublishBatch, RemoteIsolation, SessionCustomEvent, SessionEventName, SessionListQuery,
    SessionProvenance, SessionSummary, StartRemoteSessionRequest, WidenPolicyRequest,
    WorkspaceSource,
};

const CONTEXT: &str = "6f1c2d3e-4b5a-4c6d-8e7f-0a1b2c3d4e5f";

fn round_trip<T: Serialize + DeserializeOwned>(wire: &Value) -> Value {
    let typed: T = serde_json::from_value(wire.clone()).expect("decodes");
    serde_json::to_value(&typed).expect("encodes")
}

fn assert_round_trip<T: Serialize + DeserializeOwned>(wire: Value) {
    assert_eq!(round_trip::<T>(&wire), wire);
}

#[test]
fn modes_and_their_availability_round_trip() {
    assert_round_trip::<ModeAvailabilityReport>(json!({
        "surface": "phone",
        "modes": [
            {"mode": "unrestricted", "availability": {"state": "unavailable", "reason": "not_on_this_surface"}},
            {"mode": "sandboxed", "availability": {"state": "unavailable", "reason": "not_on_this_surface"}},
            {"mode": "remote", "availability": {"state": "available"}}
        ]
    }));
    let unavailable: ModeAvailability =
        serde_json::from_value(json!({"state": "unavailable", "reason": "no_sandbox_backend"}))
            .expect("decodes");
    assert_eq!(
        unavailable,
        ModeAvailability::Unavailable {
            reason: ModeUnavailable::NoSandboxBackend
        }
    );
    assert!(!unavailable.is_available());
}

#[test]
fn the_instance_policy_allows_only_what_it_lists() {
    let policy: InstanceModePolicy =
        serde_json::from_value(json!({"allowed": ["remote"]})).expect("decodes");
    assert!(policy.allows(ExecutionMode::Remote));
    assert!(!policy.allows(ExecutionMode::Unrestricted));
    assert!(
        serde_json::from_value::<InstanceModePolicy>(json!({"allowed": [], "extra": 1})).is_err()
    );
}

#[test]
fn a_session_row_carries_its_mode_and_provenance() {
    let wire = json!({
        "context_id": CONTEXT,
        "title": "fix the build",
        "agent": "developer_agent",
        "mode": "sandboxed",
        "provenance": {"kind": "device", "device_id": "dev-1"},
        "state": "awaiting_approval",
        "pending_approvals": 1,
        "created_at": "2026-11-28T10:00:00Z",
        "updated_at": "2026-11-28T10:05:00Z"
    });
    assert_round_trip::<SessionSummary>(wire.clone());
    let row: SessionSummary = serde_json::from_value(wire).expect("decodes");
    assert!(row.provenance.is_device_reported());
    assert!(!SessionProvenance::Instance.is_device_reported());
    assert_round_trip::<SessionListQuery>(
        json!({"states": ["running"], "modes": ["remote"], "limit": 20}),
    );
    assert_round_trip::<SessionListQuery>(json!({}));
}

#[test]
fn publish_batches_and_acks_round_trip() {
    assert_round_trip::<PublishBatch>(json!({
        "context_id": CONTEXT,
        "events": [{
            "seq": 0,
            "turn": 0,
            "event": {"type": "RUN_STARTED", "timestamp": "2026-11-28T10:00:00Z", "threadId": CONTEXT, "runId": "r1"}
        }]
    }));
    assert_round_trip::<PublishAck>(json!({"acknowledged": 41}));
    assert_round_trip::<PublishAck>(json!({"acknowledged": null}));
}

#[test]
fn control_commands_round_trip() {
    for command in [
        json!({"kind": "approve", "call_id": "call-1"}),
        json!({"kind": "deny", "call_id": "call-1", "feedback": "use the staging bucket"}),
        json!({"kind": "steer", "text": "stop and summarise"}),
        json!({"kind": "cancel"}),
    ] {
        assert_round_trip::<ControlSendRequest>(json!({"command": command}));
    }
    assert_round_trip::<ControlEnvelope>(json!({
        "seq": 7,
        "context_id": CONTEXT,
        "device_id": "dev-1",
        "command": {"kind": "cancel"},
        "sent_by": "user-1",
        "created_at": "2026-11-28T10:00:00Z",
        "expires_at": "2026-11-28T10:15:00Z"
    }));
    assert_round_trip::<ControlAck>(json!({"through": 7}));
}

#[test]
fn remote_sessions_and_workspaces_round_trip() {
    for workspace in [
        json!({"kind": "none"}),
        json!({"kind": "repository_checkout", "repository": "acme/api", "git_ref": "main"}),
        json!({"kind": "uploaded_bundle", "upload_ids": ["u1", "u2"]}),
    ] {
        assert_round_trip::<WorkspaceSource>(workspace.clone());
        assert_round_trip::<StartRemoteSessionRequest>(json!({
            "agent": "developer_agent",
            "prompt": "triage the open issues",
            "workspace": workspace
        }));
    }
    let isolation: RemoteIsolation = serde_json::from_value(json!("micro_vm")).expect("decodes");
    assert!(isolation > RemoteIsolation::Sandbox);
}

#[test]
fn schedules_round_trip() {
    assert_round_trip::<CreateScheduleRequest>(json!({
        "name": "nightly triage",
        "agent": "developer_agent",
        "prompt": "triage",
        "workspace": {"kind": "none"},
        "cadence": {"cron": "0 2 * * *"}
    }));
}

#[test]
fn a_decision_response_carries_the_recorded_outcome() {
    assert_round_trip::<ApprovalDecisionRequest>(
        json!({"decision": {"kind": "deny", "feedback": "no"}}),
    );
    assert_round_trip::<ApprovalDecisionRequest>(
        json!({"decision": {"kind": "allow_for_session"}}),
    );
    let later = json!({
        "call_id": "call-1",
        "recording": "already_decided",
        "outcome": {"kind": "allowed"},
        "decided_by": "user-1",
        "decided_at": "2026-11-28T10:01:00Z"
    });
    assert_round_trip::<ApprovalDecisionResponse>(later.clone());
    let timed_out = json!({
        "call_id": "call-1",
        "recording": "expired",
        "outcome": {"kind": "timed_out"},
        "decided_at": "2026-11-28T10:15:00Z"
    });
    let response: ApprovalDecisionResponse =
        serde_json::from_value(timed_out.clone()).expect("decodes");
    assert_eq!(response.recording, DecisionRecording::Expired);
    assert!(!response.outcome.allows());
    assert!(response.decided_by.is_none());
    assert!(!ApprovalOutcome::TimedOut.allows());
    assert_round_trip::<ApprovalDecisionResponse>(timed_out);
}

#[test]
fn session_custom_events_are_named_by_their_tag() {
    let opened = json!({
        "name": "session_opened",
        "value": {"mode": "remote", "provenance": {"kind": "instance"}}
    });
    assert_round_trip::<SessionCustomEvent>(opened.clone());
    let event: SessionCustomEvent = serde_json::from_value(opened).expect("decodes");
    assert_eq!(event.name(), SessionEventName::SessionOpened);
    assert_eq!(event.name().as_str(), "session_opened");
    assert_round_trip::<SessionCustomEvent>(json!({
        "name": "approval_decided",
        "value": {"call_id": "call-1", "outcome": {"kind": "denied", "feedback": "no"}, "decided_by": "user-1", "decided_at": "2026-11-28T10:01:00Z"}
    }));
    assert_round_trip::<WidenPolicyRequest>(json!({
        "context_id": CONTEXT,
        "call_id": "call-2",
        "widening": {"kind": "destination", "host": "registry.npmjs.org", "port": 443}
    }));
}
