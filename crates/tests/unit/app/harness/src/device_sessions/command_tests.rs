//! A control the owner sent a device's session becomes the run's control
//! command: an allow keeps its input hash, and one with none is refused.

use std::path::PathBuf;

use chrono::Utc;
use serde_json::Value;
use systemprompt_engine::run::{PermissionAsk, PromptInput, Reply};
use systemprompt_engine::store::{CallId as EngineCallId, SessionId};
use systemprompt_harness::command::{
    ControlCommand, steered_agent, steered_name, steered_resume_agent,
};
use systemprompt_harness::device_sessions::control_command;
use systemprompt_identifiers::engine::PermissionId;
use systemprompt_identifiers::{AgentName, CallId, MessageId};
use systemprompt_models::sessions::{
    ApprovalDecisionResponse, ApprovalOutcome, DecisionRecording, DeviceControl, RecordedDecision,
};

const SESSION: &str = "ses_00000000000010000000000001";
const PERMISSION: &str = "per_00000000000010000000000003";

fn session() -> SessionId {
    SessionId::parse(SESSION).unwrap()
}

fn held() -> Vec<PermissionAsk> {
    vec![PermissionAsk {
        id: PermissionId::parse(PERMISSION).unwrap(),
        session: session(),
        call_id: EngineCallId::try_new("call-1").unwrap(),
        tool: "bash".to_owned(),
        permission: "bash".to_owned(),
        patterns: Vec::new(),
        always: Vec::new(),
        title: "run".to_owned(),
        metadata: Value::Null,
        input: Value::Null,
        target: None,
    }]
}

fn decided(outcome: ApprovalOutcome) -> RecordedDecision {
    RecordedDecision::from_recorded(&ApprovalDecisionResponse {
        call_id: CallId::new("call-1"),
        recording: DecisionRecording::Recorded,
        outcome,
        decided_by: None,
        decided_by_name: None,
        decided_at: Utc::now(),
        applied: None,
    })
    .unwrap()
}

fn template(agent: Option<&str>) -> PromptInput {
    PromptInput {
        session_id: session(),
        directory: PathBuf::from("/work"),
        text: String::new(),
        attachments: Vec::new(),
        agent: agent.map(str::to_owned),
        resume_agent: None,
        model: None,
        delivery: systemprompt_models::session::run::Delivery::Steer,
        form: None,
        effort: None,
        approval: None,
        activate: Vec::new(),
    }
}

#[test]
fn a_steer_naming_an_agent_carries_it_to_the_run() {
    assert_eq!(
        control_command(
            &DeviceControl::Steer {
                message_id: MessageId::generate(),
                text: "plan first".to_owned(),
                context: Vec::new(),
                activate: Vec::new(),
                agent: Some(AgentName::new("plan")),
                resume_agent: None,
            },
            &session(),
            &[]
        ),
        Some(ControlCommand::Steer {
            text: "plan first".to_owned(),
            activate: Vec::new(),
            agent: Some(AgentName::new("plan")),
            resume_agent: None,
        })
    );
}

#[test]
fn a_steer_naming_a_resume_agent_carries_it_to_the_run() {
    assert_eq!(
        control_command(
            &DeviceControl::Steer {
                message_id: MessageId::generate(),
                text: "plan first".to_owned(),
                context: Vec::new(),
                activate: Vec::new(),
                agent: Some(AgentName::new("plan")),
                resume_agent: Some(AgentName::new("developer")),
            },
            &session(),
            &[]
        ),
        Some(ControlCommand::Steer {
            text: "plan first".to_owned(),
            activate: Vec::new(),
            agent: Some(AgentName::new("plan")),
            resume_agent: Some(AgentName::new("developer")),
        })
    );
}

#[test]
fn a_steers_agent_wins_over_the_runs_and_none_keeps_the_runs() {
    let run = template(Some("developer"));
    assert_eq!(
        steered_agent(&run, Some(AgentName::new("plan"))).as_deref(),
        Some("plan")
    );
    assert_eq!(steered_agent(&run, None).as_deref(), Some("developer"));
    assert_eq!(steered_agent(&template(None), None), None);
}

#[test]
fn a_run_that_began_as_plan_names_no_agent_for_a_steer_that_names_none() {
    let run = template(Some("plan"));
    assert_eq!(steered_agent(&run, None), None);
    assert_eq!(
        steered_agent(&run, Some(AgentName::new("developer"))).as_deref(),
        Some("developer")
    );
    assert_eq!(steered_name(Some("plan"), None), None);
    assert_eq!(
        steered_name(Some("developer"), None).as_deref(),
        Some("developer")
    );
    assert_eq!(
        steered_name(Some("plan"), Some(AgentName::new("plan"))).as_deref(),
        Some("plan")
    );
}

#[test]
fn a_steers_resume_agent_wins_over_the_runs_and_none_keeps_the_runs() {
    let mut run = template(Some("plan"));
    assert_eq!(steered_resume_agent(&run, None), None);
    assert_eq!(
        steered_resume_agent(&run, Some(AgentName::new("developer"))).as_deref(),
        Some("developer")
    );
    run.resume_agent = Some("build".to_owned());
    assert_eq!(steered_resume_agent(&run, None).as_deref(), Some("build"));
    assert_eq!(
        steered_resume_agent(&run, Some(AgentName::new("developer"))).as_deref(),
        Some("developer")
    );
}

#[test]
fn a_steer_and_a_cancel_pass_through() {
    assert_eq!(
        control_command(
            &DeviceControl::Steer {
                message_id: MessageId::generate(),
                text: "also".to_owned(),
                context: Vec::new(),
                activate: Vec::new(),
                agent: None,
                resume_agent: None,
            },
            &session(),
            &[]
        ),
        Some(ControlCommand::Steer {
            text: "also".to_owned(),
            activate: Vec::new(),
            agent: None,
            resume_agent: None,
        })
    );
    assert_eq!(
        control_command(&DeviceControl::Cancel, &session(), &[]),
        Some(ControlCommand::Abort {})
    );
}

#[test]
fn an_allow_keeps_its_input_hash_and_answers_the_held_call() {
    let control =
        DeviceControl::Decided(decided(ApprovalOutcome::Allowed).bound_to("abc".to_owned()));
    assert_eq!(
        control_command(&control, &session(), &held()),
        Some(ControlCommand::Reply {
            id: PermissionId::parse(PERMISSION).unwrap(),
            reply: Reply::Once,
            input_hash: Some("abc".to_owned()),
        })
    );
}

#[test]
fn an_allow_with_no_hash_or_for_a_call_not_held_is_no_command() {
    let unbound = DeviceControl::Decided(decided(ApprovalOutcome::Allowed));
    assert_eq!(control_command(&unbound, &session(), &held()), None);
    let bound =
        DeviceControl::Decided(decided(ApprovalOutcome::Allowed).bound_to("abc".to_owned()));
    assert_eq!(control_command(&bound, &session(), &[]), None);
}

#[test]
fn a_deny_rejects_without_a_hash() {
    let control = DeviceControl::Decided(decided(ApprovalOutcome::Denied {
        feedback: Some("no".to_owned()),
    }));
    assert_eq!(
        control_command(&control, &session(), &held()),
        Some(ControlCommand::Reply {
            id: PermissionId::parse(PERMISSION).unwrap(),
            reply: Reply::Reject {
                feedback: Some("no".to_owned())
            },
            input_hash: None,
        })
    );
}
