//! What the proxy does with a remote role's MCP request.
//!
//! A remote role's credential (caller purpose `remote-session:<context id>`)
//! reaches an MCP server's endpoint through the role gate. On an external
//! server it is refused ([`ProxyError::RoleRefusedExternal`]): there it would
//! act with its owner's per-user third-party credentials. On a managed server
//! each `tools/call` it sends is evaluated by the instance's governance chain
//! (deny rules, require-approval, rate rules; the one evaluation that charges
//! the role's call) and the decision is recorded with the role's purpose,
//! before the frame is forwarded. The body is read once, strictly
//! ([`read_strict`]), and the frame forwarded is that value written back:
//!
//! - an allow or a warn on a tool the server's tool policy allows is forwarded;
//! - a pending verdict (require-approval), or a tool the tool policy marks
//!   `prompt` (or names no policy for), needs its owner's approval: the
//!   held-call ledger must spend the allow of the held call the frame names
//!   (`_meta` key `HELD_CALL_META_KEY`), for this role's session and owner,
//!   this server and tool and these arguments, or, for a frame naming no held
//!   call, find the session's standing grant for this server and tool;
//!   otherwise it is refused. An admitted call is recorded as its own allow
//!   naming the held call or the standing grant that admitted it;
//! - a deny, a tool the tool policy denies, a frame naming no valid tool, a
//!   batch carrying a `tools/call`, an unreadable or ambiguous body, or an
//!   evaluation or approval check that could not run is answered with a
//!   JSON-RPC error whose `data.reason` names why, and never reaches the
//!   server. Every refusal is recorded with the role's purpose: a governance
//!   deny by the evaluation itself, every other one as its own decision. No
//!   record carries the call's arguments.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod approval;
mod frame;
mod strict;
mod verdict;

use axum::Json;
use axum::body::Body;
use axum::extract::Request;
use axum::http::Method;
use axum::response::{IntoResponse, Response};
use systemprompt_identifiers::{CallId, McpToolName, ServiceName};
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::is_role_purpose;
use systemprompt_runtime::AppContext;
use systemprompt_traits::HeldCallAdmission;

pub use frame::{RoleFrame, classify};
pub use strict::read_strict;
pub use verdict::{ROLE_CALL_REFUSED, RoleVerdict, admitted, refusal, verdict};

use super::super::backend::{MCP_REQUEST_BODY_LIMIT, ProxyError, RequestBuilder};
use super::external_governance::{
    Settled, decide, record_admission, record_invalid_name, record_refusal,
};
use approval::HeldCheck;

const HELD_CALL_POLICY: &str = "held_call_approval";
const TOOL_POLICY: &str = "tool_policy";
const FRAME_POLICY: &str = "role_frame_validation";
const GOVERNANCE_POLICY: &str = "governance_chain";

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
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(RoleGate::Forward(Request::from_parts(
            parts,
            Body::from(bytes),
        )));
    }
    let Some(frame) = read_strict(&bytes) else {
        return Ok(refuse_unreadable(ctx, service, caller).await);
    };
    if let Some(answered) = judge(ctx, service, caller, &frame).await {
        return Ok(answered);
    }
    Ok(serde_json::to_vec(&frame).map_or_else(
        |error| {
            tracing::warn!(%error, %service, "a judged role frame could not be written back");
            unreadable()
        },
        |judged| RoleGate::Forward(Request::from_parts(parts, Body::from(judged))),
    ))
}

const UNREADABLE: &str = "unreadable_frame";

fn unreadable() -> RoleGate {
    answer(
        &serde_json::Value::Null,
        UNREADABLE,
        "a remote role's request must be one readable JSON-RPC frame, with no duplicate key and every number exact",
    )
}

async fn refuse_unreadable(
    ctx: &AppContext,
    service: &ServiceName,
    caller: &RequestContext,
) -> RoleGate {
    let refused = Settled {
        service,
        tool: "",
        policy: FRAME_POLICY,
        detail: UNREADABLE.to_owned(),
    };
    record_refusal(ctx, caller, &refused).await;
    unreadable()
}

// JSON: the frame as the strict read gave it, judged and then forwarded.
async fn judge(
    ctx: &AppContext,
    service: &ServiceName,
    caller: &RequestContext,
    frame: &serde_json::Value,
) -> Option<RoleGate> {
    match classify(frame) {
        RoleFrame::Pass => None,
        RoleFrame::Unreadable => Some(refuse_unreadable(ctx, service, caller).await),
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
            held,
        } => {
            let call = Call {
                service,
                tool: &tool,
                held: held.as_ref(),
            };
            govern_call(ctx, caller, call, arguments)
                .await
                .map(|(reason, message)| answer(&id, reason, &message))
        },
    }
}

struct Call<'a> {
    service: &'a ServiceName,
    tool: &'a McpToolName,
    held: Option<&'a CallId>,
}

async fn govern_call(
    ctx: &AppContext,
    caller: &RequestContext,
    call: Call<'_>,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    arguments: serde_json::Value,
) -> Option<(&'static str, String)> {
    let policy = approval::tool_policy(ctx, call.service, call.tool)
        .inspect_err(|error| tracing::warn!(%error, service = %call.service, "no tool policy"));
    let decision = decide(
        ctx,
        caller,
        call.service,
        call.tool.as_str(),
        arguments.clone(),
    )
    .await;
    let judged = match policy {
        Ok(policy) => verdict(decision.as_ref(), policy),
        Err(_) => verdict(None, None),
    };
    let settled = match judged {
        RoleVerdict::NeedsApproval => approve(ctx, caller, &call, &arguments).await,
        other => other,
    };
    let (reason, message) = match settled {
        RoleVerdict::Forward => return None,
        RoleVerdict::NeedsApproval => (
            "approval_missing",
            "this call needs its owner's approval".to_owned(),
        ),
        RoleVerdict::Refuse { reason, message } => (reason, message),
    };
    if reason != "policy_denied" {
        let refused = Settled {
            service: call.service,
            tool: call.tool.as_str(),
            policy: refusing_policy(reason),
            detail: reason.to_owned(),
        };
        record_refusal(ctx, caller, &refused).await;
    }
    Some((reason, message))
}

fn refusing_policy(reason: &str) -> &'static str {
    if reason.starts_with("approval_") {
        HELD_CALL_POLICY
    } else if reason == "governance_unavailable" {
        GOVERNANCE_POLICY
    } else {
        TOOL_POLICY
    }
}

async fn approve(
    ctx: &AppContext,
    caller: &RequestContext,
    call: &Call<'_>,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    arguments: &serde_json::Value,
) -> RoleVerdict {
    let check = HeldCheck {
        service: call.service,
        tool: call.tool,
        held: call.held,
        arguments,
    };
    let admission = approval::admit(ctx, caller, check).await;
    let admitted_by = match (admission, call.held) {
        (Some(HeldCallAdmission::Spent), Some(held)) => Some(format!("held call {held}")),
        (Some(HeldCallAdmission::Standing), _) => Some("the session's standing grant".to_owned()),
        _ => None,
    };
    if let Some(detail) = admitted_by {
        let admitted = Settled {
            service: call.service,
            tool: call.tool.as_str(),
            policy: HELD_CALL_POLICY,
            detail,
        };
        record_admission(ctx, caller, &admitted).await;
    }
    admitted(admission)
}
