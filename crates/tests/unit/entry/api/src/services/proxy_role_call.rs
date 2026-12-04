//! A remote role's MCP request at the proxy: refused on an external server,
//! and on a managed server each `tools/call` read for governance, forwarded on
//! an allow, a warn or a pending verdict, and answered as a JSON-RPC error on
//! a deny, an unreadable frame or an evaluation that could not run.

use std::borrow::Cow;

use axum::http::StatusCode;
use axum::response::IntoResponse;
use systemprompt_api::services::proxy::ProxyError;
use systemprompt_api::services::proxy::service::role_call::{
    ROLE_CALL_REFUSED, RoleFrame, RoleVerdict, classify, is_role_caller, refusal,
    refuse_on_external, verdict,
};
use systemprompt_governance::authz::{Decision, DenyReason, MatchedBy, PendingReason};
use systemprompt_identifiers::{
    Actor, AgentName, ContextId, McpToolName, ServiceName, SessionId, TraceId, UserId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::role_purpose;

fn caller(purpose: Option<String>) -> RequestContext {
    let context = RequestContext::new(
        SessionId::generate(),
        TraceId::generate(),
        ContextId::generate(),
        AgentName::try_new("test-agent").expect("agent name"),
        Actor::user(UserId::new("role-owner")),
    );
    match purpose {
        Some(purpose) => context.with_caller_purpose(purpose),
        None => context,
    }
}

fn role() -> RequestContext {
    caller(Some(role_purpose(&ContextId::generate())))
}

#[test]
fn only_a_role_purpose_marks_a_role_caller() {
    assert!(is_role_caller(Some(&role())));
    assert!(!is_role_caller(Some(&caller(None))));
    assert!(!is_role_caller(Some(&caller(Some(
        "farm:run-1".to_owned()
    )))));
    assert!(!is_role_caller(None));
}

#[test]
fn a_role_is_refused_an_external_server_with_a_named_reason() {
    let service = ServiceName::new("github");
    let refused = refuse_on_external(&service, Some(&role())).expect_err("refused");
    assert!(matches!(refused, ProxyError::RoleRefusedExternal { .. }));
    assert_eq!(refused.error_key(), "role_refused_external_server");
    assert_eq!(refused.to_status_code(), StatusCode::FORBIDDEN);
    assert_eq!(refused.into_response().status(), StatusCode::FORBIDDEN);

    assert!(refuse_on_external(&service, Some(&caller(None))).is_ok());
    assert!(refuse_on_external(&service, None).is_ok());
}

#[test]
fn a_tools_call_is_read_with_its_id_tool_and_arguments() {
    let body = br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"send_message","arguments":{"to":"a"}}}"#;
    assert_eq!(
        classify(body),
        RoleFrame::Call {
            id: serde_json::json!(7),
            tool: McpToolName::new("send_message"),
            arguments: serde_json::json!({"to": "a"}),
        }
    );
}

#[test]
fn frames_that_are_not_a_tools_call_pass() {
    for body in [
        &b""[..],
        b"  ",
        br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        br#"[{"jsonrpc":"2.0","id":3,"method":"tools/list"}]"#,
    ] {
        assert_eq!(
            classify(body),
            RoleFrame::Pass,
            "{}",
            String::from_utf8_lossy(body)
        );
    }
}

#[test]
fn a_frame_the_proxy_cannot_govern_is_refused() {
    assert_eq!(classify(b"not json"), RoleFrame::Unreadable);
    assert_eq!(
        classify(br#"[{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x"}}]"#),
        RoleFrame::Unreadable
    );
    assert!(matches!(
        classify(br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{}}"#),
        RoleFrame::InvalidName { raw_name: None, .. }
    ));
    assert!(matches!(
        classify(br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":5}}"#),
        RoleFrame::InvalidName {
            raw_name: Some(_),
            ..
        }
    ));
}

#[test]
fn an_allow_a_warn_and_a_pending_verdict_forward_and_a_deny_refuses() {
    let deny = DenyReason::PolicyViolation {
        policy: "deny_rules".to_owned(),
        detail: Cow::Borrowed("blocked"),
    };
    assert_eq!(
        verdict(Some(&Decision::Allow {
            matched_by: MatchedBy::DefaultIncluded,
        })),
        RoleVerdict::Forward
    );
    assert_eq!(
        verdict(Some(&Decision::Warn {
            reason: deny.clone(),
        })),
        RoleVerdict::Forward
    );
    assert_eq!(
        verdict(Some(&Decision::Pending {
            reason: PendingReason::ApprovalRequired {
                tool: McpToolName::new("mcp__systemprompt__send_message"),
                rule: "prompt".to_owned(),
            },
        })),
        RoleVerdict::Forward,
        "a held call waits in the role session's approval flow, not at the proxy"
    );
    assert!(matches!(
        verdict(Some(&Decision::Deny { reason: deny })),
        RoleVerdict::Refuse {
            reason: "policy_denied",
            ..
        }
    ));
    assert!(matches!(
        verdict(None),
        RoleVerdict::Refuse {
            reason: "governance_unavailable",
            ..
        }
    ));
}

#[test]
fn a_refusal_is_a_json_rpc_error_naming_its_reason() {
    let body = refusal(&serde_json::json!("req-1"), "policy_denied", "refused");
    assert_eq!(body["jsonrpc"], "2.0");
    assert_eq!(body["id"], "req-1");
    assert_eq!(body["error"]["code"], ROLE_CALL_REFUSED);
    assert_eq!(body["error"]["data"]["reason"], "policy_denied");
    assert!(body.get("result").is_none());
}
