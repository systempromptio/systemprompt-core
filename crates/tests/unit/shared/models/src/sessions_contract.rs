use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use systemprompt_models::sessions::{
    AbsolutePath, ApprovalDecisionRequest, ApprovalDecisionResponse, ApprovalOutcome, ApprovalView,
    ArgumentRedaction, ClientControl, ClientSessionEvent, ControlAck, ControlEnvelope,
    ControlSendRequest, CreateScheduleRequest, DecisionRecording, DeviceControl, EmptyModePolicy,
    EngineChangedPayload, ExecutionMode, InstanceModePolicy, ModeAvailability,
    ModeAvailabilityReport, ModeUnavailable, PolicyWidening, PublishAck, PublishBatch,
    RecordedDecision, RemoteIsolation, RemoteRoleControl, RemoteRoleLine, RenameSessionRequest,
    ScheduleDetail, ScheduleSummary, SessionCursor, SessionCustomEvent, SessionEvent,
    SessionEventName, SessionListQuery, SessionProvenance, SessionState, SessionSummary,
    SetSessionArchivedRequest, StartRemoteSessionRequest, TurnIndex, WidenPolicyRequest,
    WorkspaceSource,
};

use systemprompt_identifiers::engine::{IdClock, SessionId as EngineSessionId};
use systemprompt_identifiers::{AgentName, MessageId, ScheduledJobId};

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
        serde_json::from_value::<InstanceModePolicy>(json!({"allowed": ["remote"], "extra": 1}))
            .is_err()
    );
}

#[test]
fn an_empty_instance_policy_is_refused() {
    assert!(serde_json::from_value::<InstanceModePolicy>(json!({"allowed": []})).is_err());
    assert_eq!(InstanceModePolicy::try_new([]), Err(EmptyModePolicy));
    let policy = InstanceModePolicy::try_new([ExecutionMode::Remote, ExecutionMode::Remote])
        .expect("one mode");
    assert_eq!(policy.allowed().len(), 1);
    assert_round_trip::<InstanceModePolicy>(json!({"allowed": ["sandboxed", "remote"]}));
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
        "archived": false,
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
    assert!(
        serde_json::from_value::<PublishBatch>(json!({"context_id": CONTEXT, "events": []}))
            .is_err()
    );
    assert_round_trip::<PublishBatch>(json!({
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
fn a_steers_agent_is_optional_and_carried_to_the_device() {
    let old: ControlSendRequest = serde_json::from_value(
        json!({"command": {"kind": "steer", "message_id": "msg-1", "text": "go on"}}),
    )
    .expect("a steer written before the agent field reads");
    let ClientControl::Steer { agent, .. } = &old.command else {
        panic!("a steer");
    };
    assert_eq!(agent, &None);
    let device = DeviceControl::from(old.command.clone());
    assert!(matches!(device, DeviceControl::Steer { agent: None, .. }));
    assert_eq!(
        serde_json::to_value(&device).unwrap(),
        json!({"kind": "steer", "message_id": "msg-1", "text": "go on"}),
        "a steer that names no agent writes no agent field"
    );
    let named = ClientControl::Steer {
        message_id: MessageId::new("msg-2"),
        text: "plan it".to_owned(),
        context: Vec::new(),
        activate: Vec::new(),
        agent: Some(AgentName::new("plan")),
        resume_agent: None,
    };
    assert!(matches!(
        DeviceControl::from(named),
        DeviceControl::Steer { agent: Some(agent), .. } if agent.as_str() == "plan"
    ));
    let role: RemoteRoleControl =
        serde_json::from_value(json!({"do": "steer", "text": "go on"})).expect("an old role steer");
    assert!(matches!(role, RemoteRoleControl::Steer { agent: None, .. }));
}

#[test]
fn a_resume_agent_is_optional_carried_and_written_only_when_named() {
    let old: ControlSendRequest = serde_json::from_value(
        json!({"command": {"kind": "steer", "message_id": "msg-1", "text": "go on", "agent": "plan"}}),
    )
    .expect("a steer written before the resume_agent field reads");
    let ClientControl::Steer { resume_agent, .. } = &old.command else {
        panic!("a steer");
    };
    assert_eq!(resume_agent, &None);
    let device = DeviceControl::from(old.command.clone());
    assert_eq!(
        serde_json::to_value(&device).unwrap(),
        json!({"kind": "steer", "message_id": "msg-1", "text": "go on", "agent": "plan"}),
        "a steer that names no resume agent writes no resume_agent field"
    );
    let named = ClientControl::Steer {
        message_id: MessageId::new("msg-2"),
        text: "plan it".to_owned(),
        context: Vec::new(),
        activate: Vec::new(),
        agent: Some(AgentName::new("plan")),
        resume_agent: Some(AgentName::new("developer_agent")),
    };
    assert!(matches!(
        DeviceControl::from(named),
        DeviceControl::Steer { resume_agent: Some(agent), .. } if agent.as_str() == "developer_agent"
    ));
    assert_round_trip::<ControlSendRequest>(json!({"command": {
        "kind": "steer",
        "message_id": "msg-3",
        "text": "plan it",
        "agent": "plan",
        "resume_agent": "developer_agent",
    }}));
    let role: RemoteRoleControl = serde_json::from_value(
        json!({"do": "steer", "text": "plan it", "agent": "plan", "resume_agent": "developer_agent"}),
    )
    .expect("a role steer with a resume agent");
    assert!(matches!(
        role,
        RemoteRoleControl::Steer { resume_agent: Some(agent), .. } if agent.as_str() == "developer_agent"
    ));
    let old_role: RemoteRoleControl =
        serde_json::from_value(json!({"do": "steer", "text": "go on"})).expect("an old role steer");
    assert!(matches!(
        old_role,
        RemoteRoleControl::Steer {
            resume_agent: None,
            ..
        }
    ));
}

#[test]
fn a_starts_resume_agent_is_optional_and_written_only_when_named() {
    let body = json!({
        "message_id": "msg-1",
        "agent": "plan",
        "prompt": "plan it",
        "workspace": {"kind": "none"},
    });
    let old: StartRemoteSessionRequest =
        serde_json::from_value(body.clone()).expect("a start written before resume_agent reads");
    assert_eq!(old.resume_agent, None);
    assert_eq!(serde_json::to_value(&old).unwrap(), body);
    let named = StartRemoteSessionRequest {
        resume_agent: Some(AgentName::new("developer_agent")),
        ..old
    };
    assert_eq!(
        serde_json::to_value(&named).unwrap()["resume_agent"],
        "developer_agent"
    );
    assert_round_trip::<StartRemoteSessionRequest>(serde_json::to_value(&named).unwrap());
}

#[test]
fn control_commands_round_trip() {
    for command in [
        json!({"kind": "steer", "message_id": "msg-1", "text": "stop and summarise"}),
        json!({"kind": "steer", "message_id": "msg-2", "text": "plan it", "agent": "plan"}),
        json!({"kind": "cancel"}),
    ] {
        assert_round_trip::<ControlSendRequest>(json!({"command": command}));
    }
    for decision in [
        json!({"kind": "approve", "call_id": "call-1"}),
        json!({"kind": "deny", "call_id": "call-1"}),
        json!({"kind": "decided", "call_id": "call-1", "outcome": {"kind": "allowed"}}),
    ] {
        assert!(
            serde_json::from_value::<ControlSendRequest>(json!({"command": decision})).is_err()
        );
    }
    assert_round_trip::<ControlEnvelope>(json!({
        "seq": 8,
        "context_id": CONTEXT,
        "device_id": "dev-1",
        "command": {"kind": "decided", "call_id": "call-1", "outcome": {"kind": "allowed_for_session"}},
        "sent_by": "user-1",
        "created_at": "2026-11-28T10:00:00Z",
        "expires_at": "2026-11-28T10:15:00Z"
    }));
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
            "message_id": "msg-start",
            "agent": "developer_agent",
            "prompt": "triage the open issues",
            "workspace": workspace
        }));
    }
    assert_round_trip::<StartRemoteSessionRequest>(json!({
        "message_id": "msg-start",
        "prompt": "triage the open issues",
        "workspace": {"kind": "none"},
        "approval": "allow"
    }));
    let isolation: RemoteIsolation = serde_json::from_value(json!("micro_vm")).expect("decodes");
    assert!(isolation > RemoteIsolation::Sandbox);
}

#[test]
fn a_session_is_named_and_archived() {
    assert_round_trip::<RenameSessionRequest>(json!({"title": "Quarterly notes"}));
    assert_round_trip::<SetSessionArchivedRequest>(json!({"archived": true}));
    assert_round_trip::<SessionListQuery>(json!({"archived": true}));
    assert_round_trip::<SessionListQuery>(json!({"origin": "conversation"}));
    assert_round_trip::<SessionListQuery>(json!({"origin": "schedule"}));
    assert_round_trip::<SessionListQuery>(json!({}));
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
    let stored = json!({
        "id": "0b6c8a52-3f0e-4c1d-9e2a-7b5d4c3a2f10",
        "name": "nightly triage",
        "agent": "developer_agent",
        "workspace": {"kind": "none"},
        "cadence": {"cron": "0 2 * * *"},
        "state": {"state": "paused", "reason": "repeated_failure"},
        "last_fired_at": "2026-11-28T02:00:00Z",
        "consecutive_failures": 3,
        "created_at": "2026-11-27T09:00:00Z",
        "prompt": "triage"
    });
    assert_round_trip::<ScheduleDetail>(stored.clone());
    let summary: ScheduleSummary = serde_json::from_value(stored).expect("decodes");
    assert_eq!(summary.consecutive_failures, 3);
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

fn decision(recording: &str) -> ApprovalDecisionResponse {
    serde_json::from_value(json!({
        "call_id": "call-1",
        "recording": recording,
        "outcome": {"kind": "allowed"},
        "decided_by": "user-1",
        "decided_at": "2026-11-28T10:01:00Z"
    }))
    .expect("decodes")
}

#[test]
fn a_device_is_sent_only_a_decision_this_call_recorded() {
    let recorded =
        RecordedDecision::from_recorded(&decision("recorded")).expect("recorded decision");
    assert_eq!(recorded.outcome(), &ApprovalOutcome::Allowed);
    assert!(matches!(
        DeviceControl::from(recorded),
        DeviceControl::Decided(_)
    ));
    assert!(RecordedDecision::from_recorded(&decision("already_decided")).is_none());
    assert!(RecordedDecision::from_recorded(&decision("expired")).is_none());
}

#[test]
fn an_approval_view_names_the_mode_and_provenance() {
    assert_round_trip::<ApprovalView>(json!({
        "call_id": "call-1",
        "context_id": CONTEXT,
        "agent": "developer_agent",
        "mode": "sandboxed",
        "provenance": {"kind": "device", "device_id": "dev-1"},
        "tool": "bash",
        "summary": "rm -rf build",
        "input_hash": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
        "session_allow": true,
        "widening": {"kind": "path", "path": "/srv/cache", "access": "write"},
        "requested_at": "2026-11-28T10:00:00Z",
        "expires_at": "2026-11-28T10:15:00Z"
    }));
}

#[test]
fn an_approval_names_its_rule_and_a_decision_its_decider() {
    let held = json!({
        "call_id": "call-1",
        "context_id": CONTEXT,
        "agent": "developer_agent",
        "mode": "remote",
        "provenance": {"kind": "instance"},
        "tool": "bash",
        "summary": "deploy",
        "input_hash": "",
        "session_allow": false,
        "rule": "production deploys need a person",
        "requested_at": "2026-11-28T10:00:00Z",
        "expires_at": "2026-11-28T10:15:00Z"
    });
    assert_round_trip::<ApprovalView>(held.clone());
    let view: ApprovalView = serde_json::from_value(held).expect("decodes");
    assert_eq!(
        view.rule.as_deref(),
        Some("production deploys need a person")
    );
    let decided = json!({
        "call_id": "call-1",
        "recording": "recorded",
        "outcome": {"kind": "allowed"},
        "decided_by": "user-1",
        "decided_by_name": "ada",
        "decided_at": "2026-11-28T10:01:00Z"
    });
    assert_round_trip::<ApprovalDecisionResponse>(decided.clone());
    let response: ApprovalDecisionResponse = serde_json::from_value(decided).expect("decodes");
    assert_eq!(response.decided_by_name.as_deref(), Some("ada"));
    assert_round_trip::<SessionCustomEvent>(json!({
        "name": "approval_decided",
        "value": {"call_id": "call-1", "outcome": {"kind": "allowed"}, "decided_by": "user-1", "decided_by_name": "ada", "decided_at": "2026-11-28T10:01:00Z"}
    }));
    assert!(decision("recorded").decided_by_name.is_none());
}

#[test]
fn a_path_widening_names_an_absolute_path() {
    let widening: PolicyWidening =
        serde_json::from_value(json!({"kind": "path", "path": "/srv/cache", "access": "read"}))
            .expect("decodes");
    assert!(matches!(
        widening,
        PolicyWidening::Path { ref path, .. } if path == &AbsolutePath::try_new("/srv/cache").expect("absolute")
    ));
    assert!(
        serde_json::from_value::<PolicyWidening>(
            json!({"kind": "path", "path": "relative/dir", "access": "read"})
        )
        .is_err()
    );
}

struct Marker;

impl ArgumentRedaction for Marker {
    fn redact_arguments(&self, _raw: &str) -> String {
        "[REDACTED]".to_owned()
    }

    fn redact_message(&self, _raw: &Value) -> Value {
        json!({"redacted": true})
    }
}

#[test]
fn the_client_stream_never_carries_raw_tool_arguments() {
    let raw: SessionEvent = serde_json::from_value(json!({
        "seq": 3,
        "turn": 0,
        "event": {"type": "TOOL_CALL_ARGS", "timestamp": "2026-11-28T10:00:00Z", "toolCallId": "t1", "delta": "{\"token\":\"s3cr3t\"}"}
    }))
    .expect("decodes");
    let client = serde_json::to_value(ClientSessionEvent::project(raw, &Marker)).expect("encodes");
    assert_eq!(client["seq"], json!(3));
    assert_eq!(client["event"]["delta"], json!("[REDACTED]"));
    assert!(!client.to_string().contains("s3cr3t"));

    let snapshot: SessionEvent = serde_json::from_value(json!({
        "seq": 4,
        "turn": 0,
        "event": {"type": "MESSAGES_SNAPSHOT", "timestamp": "2026-11-28T10:00:00Z", "messages": [{"args": "s3cr3t"}]}
    }))
    .expect("decodes");
    let client =
        serde_json::to_value(ClientSessionEvent::project(snapshot, &Marker)).expect("encodes");
    assert!(!client.to_string().contains("s3cr3t"));
    assert_eq!(SessionCursor(4).next(), SessionCursor(5));
    assert_eq!(TurnIndex::default(), TurnIndex(0));
}

#[test]
fn a_released_state_and_a_schedule_provenance_round_trip() {
    assert_eq!(
        serde_json::to_value(SessionState::Released).expect("encodes"),
        json!("released")
    );
    assert_eq!(
        serde_json::from_value::<SessionState>(json!("released")).expect("decodes"),
        SessionState::Released
    );
    assert_round_trip::<SessionProvenance>(
        json!({"kind": "schedule", "schedule_id": "0b7f3c2e-9a41-4d5e-8f60-1c2d3e4f5a6b"}),
    );
    let provenance: SessionProvenance = serde_json::from_value(
        json!({"kind": "schedule", "schedule_id": "0b7f3c2e-9a41-4d5e-8f60-1c2d3e4f5a6b"}),
    )
    .expect("decodes");
    assert_eq!(
        provenance,
        SessionProvenance::Schedule {
            schedule_id: ScheduledJobId::new("0b7f3c2e-9a41-4d5e-8f60-1c2d3e4f5a6b")
        }
    );
    assert!(!provenance.is_device_reported());
}

#[test]
fn a_turn_ended_line_names_its_engine_session_and_the_steers_taken() {
    let session = EngineSessionId::mint(&IdClock::new());
    let wire = json!({"line": "turn_ended", "session": session.as_str(), "steers": 2});
    assert_eq!(round_trip::<RemoteRoleLine>(&wire), wire);
    let line: RemoteRoleLine = serde_json::from_value(wire).expect("decodes");
    assert!(
        matches!(line, RemoteRoleLine::TurnEnded { session: named, steers: 2 } if named == session),
        "the line keeps the engine session and the steers the role took"
    );
    assert!(
        serde_json::from_value::<RemoteRoleLine>(
            json!({"line": "turn_ended", "session": "not-a-session", "steers": 0})
        )
        .is_err(),
        "a malformed engine session is refused"
    );
    assert!(
        serde_json::from_value::<RemoteRoleLine>(
            json!({"line": "turn_ended", "session": session.as_str()})
        )
        .is_err(),
        "a turn end that does not count the steers taken is refused"
    );
}

#[test]
fn an_engine_change_round_trips_and_reaches_a_client_without_its_body() {
    let wire = json!({
        "name": "engine_changed",
        "value": {"change": {"change": "todos_updated", "row": {"session_id": "s1", "todos": []}}, "baseline": true}
    });
    assert_round_trip::<SessionCustomEvent>(wire.clone());
    let event: SessionCustomEvent = serde_json::from_value(wire).expect("decodes");
    assert_eq!(event.name(), SessionEventName::EngineChanged);
    assert_eq!(event.name().as_str(), "engine_changed");
    assert!(!SessionEventName::is_reserved("engine_changed"));
    assert!(event.held_call().is_none());
    assert_round_trip::<SessionCustomEvent>(json!({"name": "engine_changed", "value": {}}));
    assert_eq!(
        serde_json::to_value(EngineChangedPayload {
            change: None,
            baseline: false
        })
        .expect("encodes"),
        json!({})
    );

    let raw: SessionEvent = serde_json::from_value(json!({
        "seq": 7,
        "turn": 2,
        "event": {
            "type": "CUSTOM",
            "timestamp": "2026-11-28T10:00:00Z",
            "name": "engine_changed",
            "value": {"change": {"change": "todos_updated", "row": {"session_id": "s1", "todos": []}}}
        }
    }))
    .expect("decodes");
    let client = serde_json::to_value(ClientSessionEvent::project(raw, &Marker)).expect("encodes");
    assert_eq!(client["seq"], json!(7));
    assert_eq!(client["turn"], json!(2));
    assert_eq!(client["event"]["name"], json!("engine_changed"));
    assert_eq!(client["event"]["value"], json!({}));
    let served: EngineChangedPayload =
        serde_json::from_value(client["event"]["value"].clone()).expect("decodes");
    assert!(served.change.is_none());
}
