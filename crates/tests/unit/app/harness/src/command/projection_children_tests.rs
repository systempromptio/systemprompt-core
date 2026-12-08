use std::path::PathBuf;

use systemprompt_engine::run::RunStatus;
use systemprompt_engine::store::{MessageId, PartId, SessionId};
use systemprompt_harness::command::{PermissionMode, RunEvent, SessionProjection};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::session::{AssistantMessage, Message, Part, PartBody, Usage};
use systemprompt_models::sessions::RemoteRoleLine;

const ROOT: &str = "ses_00000000000040000000000001";
const CHILD: &str = "ses_00000000000040000000000002";

fn session(id: &str) -> SessionId {
    SessionId::parse(id).unwrap()
}

fn started() -> RunEvent {
    RunEvent::Started {
        session_id: session(ROOT),
        directory: PathBuf::from("/work/project"),
        permission_mode: PermissionMode::Ask,
        product: "harness-tests".to_owned(),
        version: "0.0.0".to_owned(),
    }
}

fn reply(in_session: &str, message: &str) -> RunEvent {
    RunEvent::Message {
        message: Box::new(Message::Assistant(AssistantMessage {
            id: MessageId::parse(message).unwrap(),
            session_id: session(in_session),
            parent_id: MessageId::parse("msg_00000000000040000000000009").unwrap(),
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

fn text(in_session: &str, message: &str, part: &str, text: &str) -> RunEvent {
    RunEvent::Part {
        part: Box::new(Part {
            id: PartId::parse(part).unwrap(),
            session_id: session(in_session),
            message_id: MessageId::parse(message).unwrap(),
            created_at: 1_700_000_000_001,
            updated_at: 1_700_000_000_002,
            body: PartBody::Text {
                text: text.to_owned(),
                synthetic: false,
            },
        }),
    }
}

fn idle(in_session: &str) -> RunEvent {
    RunEvent::Status {
        session_id: session(in_session),
        status: RunStatus::Idle,
    }
}

const ROOT_MESSAGE: &str = "msg_00000000000040000000000003";
const ROOT_PART: &str = "prt_00000000000040000000000004";
const CHILD_MESSAGE: &str = "msg_00000000000040000000000005";
const CHILD_PART: &str = "prt_00000000000040000000000006";

#[test]
fn a_child_sessions_text_is_written_as_child_lines_naming_it() {
    let mut projection = SessionProjection::new();
    projection.project(&started());
    projection.project(&reply(CHILD, CHILD_MESSAGE));
    let lines = projection.project(&text(CHILD, CHILD_MESSAGE, CHILD_PART, "child says"));
    assert!(!lines.is_empty());
    for line in &lines {
        let RemoteRoleLine::Child { child_session, .. } = line else {
            panic!("a child's event must be a child line: {line:?}");
        };
        assert_eq!(child_session, &session(CHILD));
    }
}

#[test]
fn the_roots_text_stays_on_the_roots_own_lines() {
    let mut projection = SessionProjection::new();
    projection.project(&started());
    projection.project(&reply(ROOT, ROOT_MESSAGE));
    let lines = projection.project(&text(ROOT, ROOT_MESSAGE, ROOT_PART, "root says"));
    assert!(!lines.is_empty());
    assert!(
        lines
            .iter()
            .all(|line| matches!(line, RemoteRoleLine::Event { .. }))
    );
}

#[test]
fn a_child_going_idle_does_not_end_the_roots_open_text() {
    let mut projection = SessionProjection::new();
    projection.project(&started());
    projection.project(&reply(ROOT, ROOT_MESSAGE));
    projection.project(&text(ROOT, ROOT_MESSAGE, ROOT_PART, "root says"));
    projection.project(&reply(CHILD, CHILD_MESSAGE));
    projection.project(&text(CHILD, CHILD_MESSAGE, CHILD_PART, "child says"));
    let child_idle = projection.project(&idle(CHILD));
    assert!(child_idle.iter().all(|line| matches!(
        line,
        RemoteRoleLine::Child {
            event: AgUiEvent::TextMessageEnd { .. },
            ..
        }
    )));
    let root_idle = projection.project(&idle(ROOT));
    assert!(root_idle.iter().any(|line| matches!(
        line,
        RemoteRoleLine::Event {
            event: AgUiEvent::TextMessageEnd { .. }
        }
    )));
}

#[test]
fn before_the_run_starts_no_session_is_a_child() {
    let mut projection = SessionProjection::new();
    projection.project(&reply(CHILD, CHILD_MESSAGE));
    let lines = projection.project(&text(CHILD, CHILD_MESSAGE, CHILD_PART, "child says"));
    assert!(
        lines
            .iter()
            .all(|line| matches!(line, RemoteRoleLine::Event { .. }))
    );
}
