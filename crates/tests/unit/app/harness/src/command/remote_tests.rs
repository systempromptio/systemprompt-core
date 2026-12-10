use std::io::Cursor;

use serde_json::Value;
use systemprompt_harness::command::{ControlCommand, ExitStatus, Streams, confinement, execute};
use systemprompt_identifiers::AgentName;
use systemprompt_identifiers::engine::{IdClock, PermissionId};
use systemprompt_models::sessions::{ModeUnavailable, RemoteReply, RemoteRoleControl};
use systemprompt_traits::CancellationToken;

use crate::command::support::host;

#[test]
fn every_instance_command_reads_as_the_control_stream_command_of_the_same_name() {
    let id = PermissionId::mint(&IdClock::new());
    let pairs = [
        (
            RemoteRoleControl::Steer {
                text: "faster".to_owned(),
                activate: Vec::new(),
                agent: None,
                resume_agent: None,
            },
            ControlCommand::Steer {
                text: "faster".to_owned(),
                activate: Vec::new(),
                agent: None,
                resume_agent: None,
            },
        ),
        (
            RemoteRoleControl::Steer {
                text: "plan it".to_owned(),
                activate: Vec::new(),
                agent: Some(AgentName::new("plan")),
                resume_agent: None,
            },
            ControlCommand::Steer {
                text: "plan it".to_owned(),
                activate: Vec::new(),
                agent: Some(AgentName::new("plan")),
                resume_agent: None,
            },
        ),
        (
            RemoteRoleControl::Steer {
                text: "plan it".to_owned(),
                activate: Vec::new(),
                agent: Some(AgentName::new("plan")),
                resume_agent: Some(AgentName::new("build")),
            },
            ControlCommand::Steer {
                text: "plan it".to_owned(),
                activate: Vec::new(),
                agent: Some(AgentName::new("plan")),
                resume_agent: Some(AgentName::new("build")),
            },
        ),
        (RemoteRoleControl::Abort {}, ControlCommand::Abort {}),
        (RemoteRoleControl::End {}, ControlCommand::End {}),
    ];
    for (sent, read) in pairs {
        let line = serde_json::to_string(&sent).unwrap();
        assert_eq!(ControlCommand::parse(&line).unwrap(), read, "{line}");
    }
    for reply in [
        RemoteReply::Once,
        RemoteReply::Always,
        RemoteReply::Reject {
            feedback: Some("no".to_owned()),
        },
    ] {
        let line = serde_json::to_string(&RemoteRoleControl::Reply {
            id: id.clone(),
            reply,
            input_hash: Some("a".repeat(64)),
        })
        .unwrap();
        assert!(
            matches!(ControlCommand::parse(&line).unwrap(), ControlCommand::Reply { id: read, .. } if read == id),
            "{line}"
        );
    }
}

#[test]
fn an_unconfined_process_is_not_confined() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        confinement(dir.path()),
        Err(ModeUnavailable::NoSandboxBackend)
    );
}

#[tokio::test]
async fn the_remote_role_refuses_to_run_outside_the_sandbox() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let workspace = dir.path().join("workspace");
    std::fs::create_dir_all(&workspace).unwrap();
    let mut output = Vec::new();
    let mut errors = Vec::new();
    let status = execute(
        &host,
        [
            "remote",
            "--instance",
            "http://127.0.0.1:9",
            "--workspace",
            workspace.to_str().unwrap(),
            "--prompt",
            "hi",
        ]
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect(),
        Streams {
            input: Cursor::new(String::new()),
            output: &mut output,
            errors: &mut errors,
        },
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(status, ExitStatus::Refused);
    let lines: Vec<Value> = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["line"], "refused");
    assert_eq!(lines[0]["reason"], "no_sandbox_backend");
    assert_eq!(lines[1]["line"], "finished");
    assert_eq!(lines[1]["outcome"], "refused");
}

#[test]
fn remote_takes_no_permission_mode() {
    let refused = systemprompt_harness::command::parse(
        [
            "remote",
            "--instance",
            "http://127.0.0.1:9",
            "--workspace",
            "/w",
            "--prompt",
            "p",
            "--permission-mode",
            "allow",
        ]
        .iter()
        .map(|argument| (*argument).to_owned()),
    );
    assert!(refused.is_err());
}

#[test]
fn remote_needs_the_instance_it_signs_in_to() {
    let refused = systemprompt_harness::command::parse(
        ["remote", "--workspace", "/w", "--prompt", "p"]
            .iter()
            .map(|argument| (*argument).to_owned()),
    );
    assert!(refused.is_err());
}
