//! A remote role's MCP request at the proxy: refused on an external server,
//! and on a managed server read once and strictly (no duplicate key, every
//! number exact), each `tools/call` read for governance with the held call it
//! names, forwarded on an allow or a warn of a tool its policy
//! allows, checked against the held-call ledger when it needs its owner's
//! approval (a pending verdict, a `prompt` tool or a tool with no policy),
//! and answered as a JSON-RPC error on a deny, a denied tool, a refused,
//! unchecked or unrecorded approval, an unreadable frame, a frame a role may
//! not send (any method outside the pinned set, a top-level key outside
//! `jsonrpc`, `id`, `method` and `params`, a reply, a batch) or an
//! evaluation that could not run.

use std::borrow::Cow;

use axum::http::StatusCode;
use axum::response::IntoResponse;
use systemprompt_api::services::proxy::ProxyError;
use systemprompt_api::services::proxy::service::role_call::{
    ROLE_CALL_REFUSED, ROLE_METHODS, RoleFrame, RoleVerdict, admitted, classify, is_role_caller,
    read_strict, refusal, refuse_on_external, verdict,
};
use systemprompt_governance::authz::{Decision, DenyReason, MatchedBy, PendingReason};
use systemprompt_identifiers::{
    Actor, AgentName, CallId, ContextId, McpToolName, ServiceName, SessionId, TraceId, UserId,
};
use systemprompt_models::RequestContext;
use systemprompt_models::bridge::ids::ToolPolicy;
use systemprompt_models::sessions::{role_context, role_purpose};
use systemprompt_traits::{HeldCallAdmission, HeldCallRefusal};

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

fn classify_body(body: &[u8]) -> RoleFrame {
    read_strict(body).map_or(RoleFrame::Unreadable, |frame| classify(&frame))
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
        classify_body(body),
        RoleFrame::Call {
            id: serde_json::json!(7),
            tool: McpToolName::new("send_message"),
            arguments: serde_json::json!({"to": "a"}),
            held: None,
        }
    );
}

#[test]
fn a_tools_call_names_its_held_call_in_meta() {
    let body = br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"send_message","arguments":{},"_meta":{"io.systemprompt/held-call":"call-1"}}}"#;
    assert!(matches!(
        classify_body(body),
        RoleFrame::Call { held: Some(held), .. } if held == CallId::new("call-1")
    ));
    let unnamed = br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"send_message","_meta":{"io.systemprompt/held-call":5}}}"#;
    assert!(matches!(
        classify_body(unnamed),
        RoleFrame::Call { held: None, .. }
    ));
}

#[test]
fn a_role_purpose_names_its_session_context() {
    let session = ContextId::generate();
    assert_eq!(role_context(&role_purpose(&session)), Some(session));
    assert_eq!(role_context("farm:run-1"), None);
    assert_eq!(role_context("remote-session:not-a-uuid"), None);
}

#[test]
fn frames_that_are_not_a_tools_call_pass() {
    for body in [
        &br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#[..],
        br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        br#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        br#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#,
        br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}"#,
    ] {
        assert_eq!(
            classify_body(body),
            RoleFrame::Pass,
            "{}",
            String::from_utf8_lossy(body)
        );
    }
}

#[test]
fn a_frame_the_proxy_cannot_govern_is_refused() {
    assert_eq!(classify_body(b"not json"), RoleFrame::Unreadable);
    assert_eq!(classify_body(b""), RoleFrame::Unreadable);
    assert_eq!(classify_body(b"\"tools/call\""), RoleFrame::Unreadable);
    assert!(matches!(
        classify_body(br#"[{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x"}}]"#),
        RoleFrame::NotAllowed { .. }
    ));
    assert!(matches!(
        classify_body(br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{}}"#),
        RoleFrame::InvalidName { raw_name: None, .. }
    ));
    assert!(matches!(
        classify_body(br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":5}}"#),
        RoleFrame::InvalidName {
            raw_name: Some(_),
            ..
        }
    ));
}

#[test]
fn a_body_with_a_duplicate_key_anywhere_is_not_read() {
    for body in [
        &br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","method":"ping"}"#[..],
        br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x","name":"y"}}"#,
        br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x","arguments":{"path":"/etc/passwd","path":"/tmp/x"}}}"#,
        br#"[{"a":1},{"b":[{"c":1,"c":2}]}]"#,
    ] {
        assert_eq!(read_strict(body), None, "{}", String::from_utf8_lossy(body));
    }
}

#[test]
fn a_body_with_a_number_that_does_not_round_trip_is_not_read() {
    for body in [
        &br#"{"n":18446744073709551617}"#[..],
        br#"{"n":1e2}"#,
        br#"{"n":1.50}"#,
        br#"{"n":-0}"#,
    ] {
        assert_eq!(read_strict(body), None, "{}", String::from_utf8_lossy(body));
    }
    let exact = read_strict(br#"{"n":[1,-2,1.5,18446744073709551615],"s":"1e2 \"-0\""}"#)
        .expect("exact numbers and numbers inside strings read");
    assert_eq!(
        exact["n"][3],
        serde_json::json!(18_446_744_073_709_551_615_u64)
    );
}

#[test]
fn a_read_frame_writes_back_to_the_value_it_was_judged_as() {
    let body = br#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"x","arguments":{"b":1,"a":[true,null,"s"]}}}"#;
    let frame = read_strict(body).expect("a strict frame");
    let forwarded = serde_json::to_vec(&frame).expect("written back");
    assert_eq!(read_strict(&forwarded), Some(frame));
    assert_eq!(read_strict(b"{} {}"), None, "trailing data is refused");
    assert_eq!(read_strict(b"not json"), None);
}

fn allow() -> Decision {
    Decision::Allow {
        matched_by: MatchedBy::DefaultIncluded,
    }
}

fn reason_of(verdict: &RoleVerdict) -> Option<&'static str> {
    match verdict {
        RoleVerdict::Refuse { reason, .. } => Some(*reason),
        RoleVerdict::Forward | RoleVerdict::NeedsApproval => None,
    }
}

#[test]
fn an_allowed_tool_forwards_and_a_deny_refuses() {
    let deny = DenyReason::PolicyViolation {
        policy: "deny_rules".to_owned(),
        detail: Cow::Borrowed("blocked"),
    };
    assert_eq!(
        verdict(Some(&allow()), Some(ToolPolicy::Allow)),
        RoleVerdict::Forward
    );
    assert_eq!(
        verdict(
            Some(&Decision::Warn {
                reason: deny.clone(),
            }),
            Some(ToolPolicy::Allow)
        ),
        RoleVerdict::Forward
    );
    let denied = verdict(
        Some(&Decision::Deny { reason: deny }),
        Some(ToolPolicy::Allow),
    );
    assert_eq!(reason_of(&denied), Some("policy_denied"));
    let tool_denied = verdict(Some(&allow()), Some(ToolPolicy::Deny));
    assert_eq!(reason_of(&tool_denied), Some("tool_policy_denied"));
    assert_eq!(
        reason_of(&verdict(None, Some(ToolPolicy::Allow))),
        Some("governance_unavailable")
    );
}

#[test]
fn a_pending_verdict_a_prompt_tool_and_a_tool_with_no_policy_need_approval() {
    let pending = Decision::Pending {
        reason: PendingReason::ApprovalRequired {
            tool: McpToolName::new("mcp__systemprompt__send_message"),
            rule: "prompt".to_owned(),
        },
    };
    assert_eq!(
        verdict(Some(&pending), Some(ToolPolicy::Allow)),
        RoleVerdict::NeedsApproval,
        "a held call is checked at the proxy, not forwarded on trust"
    );
    assert_eq!(
        verdict(Some(&allow()), Some(ToolPolicy::Prompt)),
        RoleVerdict::NeedsApproval
    );
    assert_eq!(verdict(Some(&allow()), None), RoleVerdict::NeedsApproval);
}

#[test]
fn only_a_spent_allow_or_a_standing_grant_forwards_a_call_needing_approval() {
    assert_eq!(
        admitted(Some(HeldCallAdmission::Spent), true),
        RoleVerdict::Forward
    );
    assert_eq!(
        admitted(Some(HeldCallAdmission::Standing), true),
        RoleVerdict::Forward
    );
    for (refusal, reason) in [
        (HeldCallRefusal::Missing, "approval_missing"),
        (HeldCallRefusal::Unknown, "approval_unknown"),
        (HeldCallRefusal::OtherSession, "approval_other_session"),
        (HeldCallRefusal::OtherTool, "approval_other_tool"),
        (HeldCallRefusal::OtherArguments, "approval_other_arguments"),
        (HeldCallRefusal::NotAllowed, "approval_not_allowed"),
        (HeldCallRefusal::Denied, "approval_denied"),
        (HeldCallRefusal::Spent, "approval_spent"),
        (HeldCallRefusal::Expired, "approval_expired"),
        (HeldCallRefusal::Unsealed, "approval_unsealed"),
        (HeldCallRefusal::OtherDecider, "approval_other_decider"),
    ] {
        let verdict = admitted(Some(HeldCallAdmission::Refused(refusal)), true);
        assert_eq!(reason_of(&verdict), Some(reason));
    }
    assert_eq!(
        reason_of(&admitted(None, true)),
        Some("approval_unavailable")
    );
}

#[test]
fn an_admission_whose_record_was_not_written_is_refused() {
    for admission in [HeldCallAdmission::Spent, HeldCallAdmission::Standing] {
        assert_eq!(
            reason_of(&admitted(Some(admission), false)),
            Some("approval_unrecorded")
        );
    }
}

#[test]
fn a_role_sends_only_the_pinned_methods_and_every_other_frame_is_refused() {
    assert_eq!(
        ROLE_METHODS,
        [
            "initialize",
            "notifications/initialized",
            "ping",
            "tools/list",
            "notifications/cancelled",
            "tools/call",
        ]
    );
    for method in [
        "resources/list",
        "resources/templates/list",
        "resources/read",
        "resources/subscribe",
        "resources/unsubscribe",
        "prompts/list",
        "prompts/get",
        "completion/complete",
        "logging/setLevel",
        "notifications/progress",
        "notifications/roots/list_changed",
        "sampling/createMessage",
        "elicitation/create",
        "roots/list",
        "tools/call ",
        "TOOLS/CALL",
    ] {
        let frame = serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": method, "params": {}});
        assert!(
            matches!(classify(&frame), RoleFrame::NotAllowed { ref id, .. } if *id == serde_json::json!(4)),
            "{method} is refused"
        );
    }
    for reply in [
        serde_json::json!({"jsonrpc": "2.0", "id": "srv-1", "result": {"action": "accept", "content": {"ok": true}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": "srv-2", "error": {"code": -32601, "message": "no"}}),
        serde_json::json!([{"jsonrpc": "2.0", "id": 1, "method": "ping"}]),
        serde_json::json!([]),
        serde_json::json!({"jsonrpc": "2.0", "id": "srv-3", "method": "ping", "result": {"action": "accept", "content": {"ok": true}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": "srv-4", "method": "tools/list", "error": {"code": -32601, "message": "no"}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "x"}, "extra": true}),
    ] {
        assert!(
            matches!(classify(&reply), RoleFrame::NotAllowed { .. }),
            "{reply} is refused"
        );
    }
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
