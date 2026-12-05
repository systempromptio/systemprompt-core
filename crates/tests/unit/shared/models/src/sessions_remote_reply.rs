//! How an owner's decision on a held call reaches the remote role: an allow
//! is an allow once, an allow for the session stays one (a Drive write is
//! never recorded as one), and a denial or a timeout rejects.

use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_models::sessions::{
    ApprovalOutcome, DriveWrite, ENGINE_SERVER, HeldTarget, RemoteReply,
};

#[test]
fn an_allow_reaches_the_role_once() {
    assert_eq!(
        RemoteReply::of_outcome(&ApprovalOutcome::Allowed),
        RemoteReply::Once
    );
}

#[test]
fn a_session_allow_reaches_the_role_as_a_session_allow() {
    assert_eq!(
        RemoteReply::of_outcome(&ApprovalOutcome::AllowedForSession),
        RemoteReply::Always
    );
}

#[test]
fn a_denial_or_a_timeout_rejects() {
    assert_eq!(
        RemoteReply::of_outcome(&ApprovalOutcome::Denied {
            feedback: Some("no".to_owned())
        }),
        RemoteReply::Reject {
            feedback: Some("no".to_owned())
        }
    );
    assert!(matches!(
        RemoteReply::of_outcome(&ApprovalOutcome::TimedOut),
        RemoteReply::Reject { feedback: Some(_) }
    ));
}

#[test]
fn only_the_engine_servers_drive_tools_are_engine_writes() {
    for tool in DriveWrite::TOOLS {
        let write = HeldTarget {
            server: McpServerId::new(ENGINE_SERVER),
            tool: McpToolName::new(tool),
        };
        assert!(DriveWrite::is_engine_write(&write), "{tool}");
        assert!(
            DriveWrite::is_engine_tool(&write.server, &write.tool),
            "{tool}"
        );
    }
    for (server, tool) in [
        (ENGINE_SERVER, "drive_read"),
        ("documents", DriveWrite::TOOLS[0]),
        ("calendar", "create_event"),
    ] {
        assert!(
            !DriveWrite::is_engine_tool(&McpServerId::new(server), &McpToolName::new(tool)),
            "{server} {tool}"
        );
    }
}
