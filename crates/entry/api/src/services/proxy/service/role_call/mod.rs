//! What the proxy does with a remote role's MCP request.
//!
//! A remote role's credential (caller purpose `remote-session:<context id>`)
//! reaches an MCP server's endpoint through the role gate. On an external
//! server it is refused ([`ProxyError::RoleRefusedExternal`]): there it would
//! act with its owner's per-user third-party credentials. On a managed server
//! a `GET` (the server's event stream) and a `DELETE` (the end of the role's
//! MCP session) pass, and a `POST` is forwarded only when its body is one
//! JSON-RPC object whose method is one of [`ROLE_METHODS`] and whose keys are
//! among [`FRAME_KEYS`]; any other method, a frame with no method or with any
//! other key (a reply to a request the server sent) or a batch is refused and
//! recorded. Each `tools/call` it sends is evaluated by the
//! instance's governance chain (deny rules, require-approval, rate rules; the
//! one evaluation that charges the role's call) and the decision is recorded
//! with the role's purpose, before the frame is forwarded. The body is read
//! once, strictly ([`read_strict`]), and the frame forwarded is that value
//! written back:
//!
//! - an allow or a warn on a tool the server's tool policy allows is forwarded,
//!   unless the owner's approval default is `ask_every_time`, when it needs its
//!   owner's approval as a pending verdict does;
//! - a pending verdict (require-approval), or a tool the tool policy marks
//!   `prompt` (or names no policy for), needs its owner's approval: the
//!   held-call ledger must spend the allow of the held call the frame names
//!   (`_meta` key `HELD_CALL_META_KEY`), for this role's session and owner,
//!   this server and tool and these arguments, or, for a frame naming no held
//!   call, find the session's standing grant for this server and tool;
//!   otherwise it is refused. An admitted call is recorded as its own allow
//!   naming the held call or the standing grant that admitted it, and is
//!   refused (`approval_unrecorded`) when that record cannot be written: a
//!   spent allow stays spent;
//! - a deny, a tool the tool policy denies, a frame naming no valid tool, a
//!   frame a role may not send, an empty, unreadable or ambiguous body, or an
//!   evaluation or approval check that could not run is answered with a
//!   JSON-RPC error whose `data.reason` names why, and never reaches the
//!   server. Every refusal is recorded with the role's purpose: a governance
//!   deny by the evaluation itself, every other one as its own decision. No
//!   record carries the call's arguments.
//!
//! Every other authenticated caller of a managed server (an A2A agent
//! runtime, a bridge or CLI client, a personal access token) is governed by
//! the same chain for each `tools/call` it posts (the sibling `caller`
//! module): an allow or a warn is forwarded, a deny is refused, and a pending
//! verdict holds the call through the held-call ledger, which waits the
//! require-approval hold for its owner's decision and then forwards the call
//! once, or answers it pending with the held call's id. A request to a managed
//! server with no caller or an anonymous one has its `tools/call` refused
//! (`caller_unidentified`) before the server, and opens no held call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod approval;
mod call;
mod caller;
mod frame;
mod strict;
mod unidentified;
mod verdict;

use axum::Json;
use axum::body::Body;
use axum::extract::Request;
use axum::http::Method;
use axum::http::request::Parts;
use axum::response::{IntoResponse, Response};
use systemprompt_identifiers::ServiceName;
use systemprompt_models::RequestContext;
use systemprompt_models::sessions::is_role_purpose;
use systemprompt_runtime::AppContext;

pub use frame::{FRAME_KEYS, ROLE_METHODS, RoleFrame, classify, classify_any};
pub use strict::read_strict;
pub use verdict::{
    CALL_PENDING, ROLE_CALL_REFUSED, RoleVerdict, admitted, pending, refusal, verdict,
};

use super::super::backend::{MCP_REQUEST_BODY_LIMIT, ProxyError, RequestBuilder};
use super::external_governance::{Settled, record_invalid_name, record_refusal};
use call::{Call, govern_call};

const FRAME_POLICY: &str = "role_frame_validation";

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

/// A governed request: forwarded on, or answered here.
#[derive(Debug)]
pub enum RoleGate {
    Forward(Request<Body>),
    Answer(Response<Body>),
}

// JSON: the JSON-RPC `id` of the refused frame, echoed in its error.
fn answer(id: &serde_json::Value, reason: &str, message: &str) -> RoleGate {
    tracing::warn!(
        reason,
        "a governed MCP request was refused before the MCP server"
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
    if !managed_mcp {
        return Ok(RoleGate::Forward(request));
    }
    match caller {
        Some(caller) if is_role_caller(Some(caller)) => govern(ctx, service, caller, request).await,
        Some(caller) if !caller.is_anonymous() => {
            caller::govern(ctx, service, caller, request).await
        },
        _ => unidentified::govern_unidentified(service, request).await,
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
    let (parts, frame) = read_posted(request).await?;
    let Some(frame) = frame else {
        return Ok(refuse_unreadable(ctx, service, caller).await);
    };
    if let Some(answered) = judge(ctx, service, caller, &frame).await {
        return Ok(answered);
    }
    Ok(forward_judged(parts, &frame, service))
}

// JSON: the posted frame as the strict read gave it, or none when unreadable.
async fn read_posted(
    request: Request<Body>,
) -> Result<(Parts, Option<serde_json::Value>), ProxyError> {
    let (parts, body) = request.into_parts();
    RequestBuilder::ensure_declared_length(&parts.headers, MCP_REQUEST_BODY_LIMIT)?;
    let bytes = RequestBuilder::read_body(body, MCP_REQUEST_BODY_LIMIT).await?;
    Ok((parts, read_strict(&bytes)))
}

// JSON: the judged frame, written back as the body the server reads.
fn forward_judged(parts: Parts, frame: &serde_json::Value, service: &ServiceName) -> RoleGate {
    serde_json::to_vec(frame).map_or_else(
        |error| {
            tracing::warn!(%error, %service, "a judged frame could not be written back");
            unreadable()
        },
        |judged| RoleGate::Forward(Request::from_parts(parts, Body::from(judged))),
    )
}

const UNREADABLE: &str = "unreadable_frame";
const NOT_ALLOWED: &str = "frame_not_allowed";

fn unreadable() -> RoleGate {
    answer(
        &serde_json::Value::Null,
        UNREADABLE,
        "a governed MCP request must be one readable JSON-RPC frame, with no duplicate key and every number exact",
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
        RoleFrame::NotAllowed { id, sent } => {
            let refused = Settled {
                service,
                tool: "",
                policy: FRAME_POLICY,
                detail: format!("{NOT_ALLOWED}: {sent}"),
            };
            record_refusal(ctx, caller, &refused).await;
            Some(answer(
                &id,
                NOT_ALLOWED,
                "a remote role may send only initialize, ping, tools/list, tools/call and their notifications, one frame at a time",
            ))
        },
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
