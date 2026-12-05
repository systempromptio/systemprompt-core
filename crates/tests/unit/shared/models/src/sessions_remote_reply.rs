//! How an owner's decision on a held call reaches the remote role: an allow
//! for the session of one of the engine's Drive writes is an allow once, so
//! the role asks before each later write; any other target keeps the
//! session allow, and a denial or a timeout rejects.

use systemprompt_identifiers::{McpServerId, McpToolName};
use systemprompt_models::sessions::{
    ApprovalOutcome, DriveWrite, ENGINE_SERVER, HeldTarget, RemoteReply,
};

fn target(server: &str, tool: &str) -> HeldTarget {
    HeldTarget {
        server: McpServerId::new(server),
        tool: McpToolName::new(tool),
    }
}

#[test]
fn a_session_allow_of_a_drive_write_reaches_the_role_once() {
    for tool in DriveWrite::TOOLS {
        let write = target(ENGINE_SERVER, tool);
        assert_eq!(
            RemoteReply::of_outcome(&ApprovalOutcome::AllowedForSession, Some(&write)),
            RemoteReply::Once,
            "{tool}"
        );
        assert_eq!(
            RemoteReply::of_outcome(&ApprovalOutcome::Allowed, Some(&write)),
            RemoteReply::Once,
            "{tool}"
        );
    }
}

#[test]
fn a_session_allow_of_any_other_target_stays_a_session_allow() {
    for other in [
        Some(target("calendar", "create_event")),
        Some(target(ENGINE_SERVER, "drive_read")),
        Some(target("documents", DriveWrite::TOOLS[0])),
        None,
    ] {
        assert_eq!(
            RemoteReply::of_outcome(&ApprovalOutcome::AllowedForSession, other.as_ref()),
            RemoteReply::Always,
            "{other:?}"
        );
    }
}

#[test]
fn a_denial_or_a_timeout_rejects_whatever_the_target() {
    let write = target(ENGINE_SERVER, DriveWrite::TOOLS[0]);
    for held in [Some(&write), None] {
        assert_eq!(
            RemoteReply::of_outcome(
                &ApprovalOutcome::Denied {
                    feedback: Some("no".to_owned())
                },
                held
            ),
            RemoteReply::Reject {
                feedback: Some("no".to_owned())
            }
        );
        assert!(matches!(
            RemoteReply::of_outcome(&ApprovalOutcome::TimedOut, held),
            RemoteReply::Reject { feedback: Some(_) }
        ));
    }
}
