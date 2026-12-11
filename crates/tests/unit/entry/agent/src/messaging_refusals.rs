//! The mapping from an agent dispatch failure to the conferred invoker's
//! error: an HTTP 401 or 403 is `Denied` carrying the status and the start
//! of the body, any other status is `Failed` with both kept in its source,
//! a body excerpt never exceeds its bound, and through the leg an agent's
//! auth refusal and a body that is not JSON-RPC reach the caller legibly.

use systemprompt_agent_entry::messaging::MessagingError;
use systemprompt_agent_entry::messaging::invoker::invoke_error;
use systemprompt_models::a2a::dispatch::{
    AGENT_BODY_EXCERPT_CHARS, AgentDispatchError, body_excerpt,
};
use systemprompt_traits::{AgentInvokeError, SessionIssueError};

use crate::messaging_rig::{RecordingIssuer, rig, turn, user};

fn refused(status: u16, body: &str) -> MessagingError {
    MessagingError::Dispatch(AgentDispatchError::Refused {
        status,
        excerpt: body_excerpt(body.as_bytes()),
    })
}

fn chain(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(source) = cause {
        text.push_str(": ");
        text.push_str(&source.to_string());
        cause = source.source();
    }
    text
}

#[test]
fn a_forbidden_answer_is_denied_with_status_and_body() {
    match invoke_error(refused(403, "forbidden by policy")) {
        AgentInvokeError::Denied(reason) => {
            assert!(reason.contains("HTTP 403"), "{reason}");
            assert!(reason.contains("forbidden by policy"), "{reason}");
        },
        other => panic!("expected Denied, got {other:?}"),
    }
}

#[test]
fn a_server_error_fails_and_keeps_status_and_body_in_its_source() {
    let error = invoke_error(refused(502, "upstream down"));
    assert!(matches!(error, AgentInvokeError::Failed(_)));
    let text = chain(&error);
    assert!(text.contains("HTTP 502"), "{text}");
    assert!(text.contains("upstream down"), "{text}");
}

#[test]
fn an_unbound_dispatch_and_an_unavailable_issuer_read_unavailable() {
    assert!(matches!(
        invoke_error(MessagingError::DispatchUnbound),
        AgentInvokeError::Unavailable
    ));
    assert!(matches!(
        invoke_error(MessagingError::Session(SessionIssueError::Unavailable)),
        AgentInvokeError::Unavailable
    ));
}

#[test]
fn a_body_excerpt_is_bounded() {
    let long = "x".repeat(AGENT_BODY_EXCERPT_CHARS * 3);
    assert_eq!(
        body_excerpt(long.as_bytes()).chars().count(),
        AGENT_BODY_EXCERPT_CHARS
    );
    assert_eq!(body_excerpt(b"short"), "short");
}

#[test]
fn a_refusal_names_its_status_and_excerpt() {
    let error = AgentDispatchError::Refused {
        status: 401,
        excerpt: "Session missing or revoked".to_owned(),
    };
    assert_eq!(
        error.to_string(),
        "the agent answered HTTP 401: Session missing or revoked"
    );
}

#[tokio::test]
async fn an_agent_auth_refusal_reaches_the_caller_as_denied_with_its_status() {
    let rig = rig(RecordingIssuer::default(), Err(401));
    let error = turn(&rig.leg, &user("alice"))
        .await
        .expect_err("the agent refused");

    match invoke_error(error) {
        AgentInvokeError::Denied(reason) => {
            assert!(reason.contains("HTTP 401"), "{reason}");
            assert!(reason.contains("Session missing or revoked"), "{reason}");
        },
        other => panic!("expected Denied, got {other:?}"),
    }
}

#[tokio::test]
async fn a_body_that_is_not_json_rpc_fails_with_its_excerpt() {
    let rig = rig(
        RecordingIssuer::default(),
        Ok("<html>gateway timeout</html>".to_owned()),
    );
    let error = turn(&rig.leg, &user("alice"))
        .await
        .expect_err("not a JSON-RPC response");

    assert!(
        error.to_string().contains("<html>gateway timeout</html>"),
        "{error}"
    );
    assert!(matches!(invoke_error(error), AgentInvokeError::Failed(_)));
}
