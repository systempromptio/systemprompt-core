//! What the proxy does with a remote role's MCP request.
//!
//! A remote role's credential (caller purpose `remote-session:<context id>`)
//! reaches an MCP server's endpoint through the role gate. On an external
//! server it is refused ([`ProxyError::RoleRefusedExternal`]): there it would
//! act with its owner's per-user third-party credentials. On a managed server
//! each `tools/call` it sends is evaluated by the instance's governance chain
//! (deny rules, require-approval, rate rules) and the decision is recorded
//! with the role's purpose, before the frame is forwarded:
//!
//! - an allow or a warn is forwarded;
//! - a deny, a frame naming no valid tool, a batch carrying a `tools/call`, an
//!   unreadable frame, or an evaluation that could not run or be recorded is
//!   answered with a JSON-RPC error whose `data.reason` names why, and never
//!   reaches the server;
//! - a pending verdict (require-approval) is forwarded: the hold for a role's
//!   call is its session's held-call flow, in which the role asks before it
//!   calls and its owner's allow is checked against the same chain, and the
//!   proxy has no key that ties a `tools/call` to that held call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::body::Body;
use axum::extract::Request;
use axum::http::Method;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use systemprompt_governance::authz::Decision;
use systemprompt_identifiers::{McpToolName, ServiceName};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::is_role_purpose;
use systemprompt_runtime::AppContext;

use super::super::backend::{MCP_REQUEST_BODY_LIMIT, ProxyError, RequestBuilder};
use super::external_governance::{decide, record_invalid_name};

pub const ROLE_CALL_REFUSED: i64 = -32001;
const TOOLS_CALL: &str = "tools/call";

#[must_use]
pub fn is_role_caller(caller: Option<&RequestContext>) -> bool {
    caller
        .and_then(RequestContext::caller_purpose)
        .is_some_and(is_role_purpose)
}

pub fn refuse_on_external(
    service: &ServiceName,
    caller: Option<&RequestContext>,
) -> Result<(), ProxyError> {
    if is_role_caller(caller) {
        tracing::warn!(%service, "a remote role's credential was refused on an external MCP server");
        return Err(ProxyError::RoleRefusedExternal {
            service: service.to_string(),
        });
    }
    Ok(())
}

/// One frame a remote role sent, as the proxy governs it.
#[derive(Debug, Clone, PartialEq)]
pub enum RoleFrame {
    Pass,
    Call {
        // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
        id: serde_json::Value,
        tool: McpToolName,
        // JSON: the tool's arguments, whose schema the MCP server owns.
        arguments: serde_json::Value,
    },
    InvalidName {
        // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
        id: serde_json::Value,
        raw_name: Option<String>,
    },
    Unreadable,
}

#[derive(Deserialize)]
struct Frame {
    #[serde(default)]
    method: Option<String>,
    // JSON: the JSON-RPC `id`, a string or a number per JSON-RPC 2.0.
    #[serde(default)]
    id: Option<serde_json::Value>,
    #[serde(default)]
    params: Option<Params>,
}

#[derive(Deserialize)]
struct Params {
    // JSON: the tool name as sent; anything but a valid name is refused.
    #[serde(default)]
    name: Option<serde_json::Value>,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    #[serde(default)]
    arguments: Option<serde_json::Value>,
}

#[must_use]
pub fn classify(body: &[u8]) -> RoleFrame {
    if body.iter().all(u8::is_ascii_whitespace) {
        return RoleFrame::Pass;
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return RoleFrame::Unreadable;
    };
    if let Some(batch) = value.as_array() {
        let calls = batch.iter().any(|frame| {
            frame.get("method").and_then(serde_json::Value::as_str) == Some(TOOLS_CALL)
        });
        return if calls {
            RoleFrame::Unreadable
        } else {
            RoleFrame::Pass
        };
    }
    let Ok(frame) = serde_json::from_value::<Frame>(value) else {
        return RoleFrame::Unreadable;
    };
    if frame.method.as_deref() != Some(TOOLS_CALL) {
        return RoleFrame::Pass;
    }
    let id = frame.id.unwrap_or(serde_json::Value::Null);
    let params = frame.params.unwrap_or(Params {
        name: None,
        arguments: None,
    });
    match params.name {
        Some(serde_json::Value::String(raw)) => match McpToolName::try_new(raw.as_str()) {
            Ok(tool) => RoleFrame::Call {
                id,
                tool,
                arguments: params.arguments.unwrap_or_else(|| serde_json::json!({})),
            },
            Err(_) => RoleFrame::InvalidName {
                id,
                raw_name: Some(raw),
            },
        },
        Some(other) => RoleFrame::InvalidName {
            id,
            raw_name: Some(other.to_string()),
        },
        None => RoleFrame::InvalidName { id, raw_name: None },
    }
}

/// What the proxy does with a governed call: forward it, or answer it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleVerdict {
    Forward,
    Refuse {
        reason: &'static str,
        message: String,
    },
}

#[must_use]
pub fn verdict(decision: Option<&Decision>) -> RoleVerdict {
    match decision {
        Some(Decision::Allow { .. } | Decision::Warn { .. } | Decision::Pending { .. }) => {
            RoleVerdict::Forward
        },
        Some(Decision::Deny { reason }) => RoleVerdict::Refuse {
            reason: "policy_denied",
            message: format!("the governance policy refused this call: {reason}"),
        },
        None => RoleVerdict::Refuse {
            reason: "governance_unavailable",
            message: "the call could not be checked against the governance policy".to_owned(),
        },
    }
}

#[must_use]
// JSON: a JSON-RPC 2.0 error response for the refused frame.
pub fn refusal(id: &serde_json::Value, reason: &str, message: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": ROLE_CALL_REFUSED,
            "message": message,
            "data": { "reason": reason },
        },
    })
}

/// A role's request after governance: forwarded on, or answered here.
#[derive(Debug)]
pub enum RoleGate {
    Forward(Request<Body>),
    Answer(Response<Body>),
}

// JSON: the JSON-RPC `id` of the refused frame, echoed in its error.
fn answer(id: &serde_json::Value, reason: &str, message: &str) -> RoleGate {
    tracing::warn!(
        reason,
        "a remote role's tools/call was refused before the MCP server"
    );
    RoleGate::Answer(Json(refusal(id, reason, message)).into_response())
}

pub(super) async fn gate(
    ctx: &AppContext,
    service: &ServiceName,
    managed_mcp: bool,
    caller: Option<&RequestContext>,
    request: Request<Body>,
) -> Result<RoleGate, ProxyError> {
    match caller {
        Some(caller) if managed_mcp && is_role_caller(Some(caller)) => {
            govern(ctx, service, caller, request).await
        },
        _ => Ok(RoleGate::Forward(request)),
    }
}

async fn govern(
    ctx: &AppContext,
    service: &ServiceName,
    caller: &RequestContext,
    request: Request<Body>,
) -> Result<RoleGate, ProxyError> {
    if request.method() != Method::POST {
        return Ok(RoleGate::Forward(request));
    }
    let (parts, body) = request.into_parts();
    RequestBuilder::ensure_declared_length(&parts.headers, MCP_REQUEST_BODY_LIMIT)?;
    let bytes = RequestBuilder::read_body(body, MCP_REQUEST_BODY_LIMIT).await?;
    let gate = match classify(&bytes) {
        RoleFrame::Pass => None,
        RoleFrame::Unreadable => Some(answer(
            &serde_json::Value::Null,
            "unreadable_frame",
            "a remote role's request must be one readable JSON-RPC frame",
        )),
        RoleFrame::InvalidName { id, raw_name } => {
            record_invalid_name(ctx, caller, service, raw_name.as_deref()).await;
            Some(answer(
                &id,
                "invalid_tool_name",
                "tools/call names no valid tool",
            ))
        },
        RoleFrame::Call {
            id,
            tool,
            arguments,
        } => match verdict(
            decide(ctx, caller, service, tool.as_str(), arguments)
                .await
                .as_ref(),
        ) {
            RoleVerdict::Forward => None,
            RoleVerdict::Refuse { reason, message } => Some(answer(&id, reason, &message)),
        },
    };
    Ok(gate.unwrap_or_else(|| RoleGate::Forward(Request::from_parts(parts, Body::from(bytes)))))
}
