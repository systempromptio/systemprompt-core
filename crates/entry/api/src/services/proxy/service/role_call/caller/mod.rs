//! A managed MCP server's `tools/call` from any caller but a remote role.
//!
//! An A2A agent runtime, a bridge or CLI client and a personal access token
//! reach an internal server only through the proxy, so the proxy governs
//! each `tools/call` they post with the instance's chain (`decide`, the one
//! evaluation that charges the call). Any other frame is forwarded as it was
//! read; a batch carrying a `tools/call`, a frame naming no valid tool and an
//! unreadable body are refused and recorded. An allow or a warn is forwarded,
//! unless the caller's approval default is `ask_every_time`: then it is held
//! as a pending verdict is, under the rule `approval_default:ask_every_time`.
//! A deny is refused. A pending verdict (require-approval) is held through
//! the held-call ledger for the caller, the server, the tool and the input:
//! the ledger waits up to the require-approval hold for the owner's decision,
//! and an allow it spends is forwarded once its admission is recorded, a call
//! still undecided is answered pending with the held call's id (a retry with
//! the same input rejoins it), and any other outcome is refused with the
//! ledger's reason. A server no longer an enabled internal server, a ledger
//! the proxy cannot read, an evaluation that could not run and a hold whose
//! timings the governance engine does not declare are refused. A caller that
//! sends the `ASKS_OWNER` header puts a held call to its own person, so its
//! hold does not wait: the call is answered pending at once, and the retry
//! it sends after the person's decision is settled the same way.
//!
//! An anonymous caller is never held for: its pending call is refused
//! `caller_unidentified` (the sibling `unidentified` module refuses its
//! `tools/call` before it is evaluated).
//!
//! A held call binds its owner, server, tool and input, not the client that
//! opened it: another client of the same owner sending the identical call
//! spends the same allow, since only the owner decides.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::body::Body;
use axum::extract::Request;
use axum::http::Method;
use axum::response::IntoResponse;
use systemprompt_governance::authz::{Decision, PendingReason};
use systemprompt_identifiers::headers::ASKS_OWNER;
use systemprompt_identifiers::{CallId, McpToolName, ServiceName};
use systemprompt_models::RequestContext;
use systemprompt_runtime::AppContext;
use systemprompt_traits::ASK_EVERY_TIME_RULE;

use super::super::super::backend::ProxyError;
use super::super::external_governance::{Settled, decide, record_invalid_name, record_refusal};
use super::frame::{RoleFrame, classify_any};
use super::verdict::pending;
use super::{FRAME_POLICY, RoleGate, answer, forward_judged, read_posted, refuse_unreadable};
use hold::hold;

mod hold;

const HELD_CALL_POLICY: &str = "held_call_approval";
const GOVERNANCE_POLICY: &str = "governance_chain";

pub(super) async fn govern(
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
    let asks_owner = parts.headers.contains_key(ASKS_OWNER);
    if let Some(answered) = judge(ctx, service, caller, &frame, asks_owner).await {
        return Ok(answered);
    }
    Ok(forward_judged(parts, &frame, service))
}

// JSON: the frame as the strict read gave it.
async fn judge(
    ctx: &AppContext,
    service: &ServiceName,
    caller: &RequestContext,
    frame: &serde_json::Value,
    asks_owner: bool,
) -> Option<RoleGate> {
    match classify_any(frame) {
        RoleFrame::Pass => None,
        RoleFrame::Unreadable => Some(refuse_unreadable(ctx, service, caller).await),
        RoleFrame::NotAllowed { id, sent } => {
            let refused = Settled {
                service,
                tool: "",
                policy: FRAME_POLICY,
                detail: format!("batched_tool_call: {sent}"),
            };
            record_refusal(ctx, caller, &refused).await;
            Some(answer(
                &id,
                "batched_tool_call",
                "the proxy governs one tools/call at a time; send it as its own frame",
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
            held: _,
        } => {
            let call = CallerCall {
                service,
                tool: &tool,
                arguments: &arguments,
                asks_owner,
            };
            governed(ctx, caller, &call, &id).await
        },
    }
}

struct CallerCall<'a> {
    service: &'a ServiceName,
    tool: &'a McpToolName,
    // JSON: the tool's arguments, whose schema the MCP server owns.
    arguments: &'a serde_json::Value,
    asks_owner: bool,
}

enum Settlement {
    Forward,
    Pending(CallId),
    Refuse(&'static str, String),
}

// JSON: the JSON-RPC `id` of the governed frame, echoed in its answer.
async fn governed(
    ctx: &AppContext,
    caller: &RequestContext,
    call: &CallerCall<'_>,
    id: &serde_json::Value,
) -> Option<RoleGate> {
    let decision = decide(
        ctx,
        caller,
        call.service,
        call.tool.as_str(),
        call.arguments.clone(),
    )
    .await;
    let settled = match decision {
        None => Settlement::Refuse(
            "governance_unavailable",
            "the call could not be checked against the governance policy".to_owned(),
        ),
        Some(Decision::Allow { .. } | Decision::Warn { .. }) => {
            if super::approval::asks_every_time(ctx, caller.user_id(), call.service).await {
                hold(ctx, caller, call, ASK_EVERY_TIME_RULE).await
            } else {
                Settlement::Forward
            }
        },
        Some(Decision::Deny { reason }) => {
            return Some(answer(
                id,
                "policy_denied",
                &format!("the governance policy refused this call: {reason}"),
            ));
        },
        Some(Decision::Pending { reason }) => {
            let PendingReason::ApprovalRequired { rule, .. } = &reason;
            hold(ctx, caller, call, rule).await
        },
    };
    match settled {
        Settlement::Forward => None,
        Settlement::Pending(call_id) => {
            tracing::info!(%call_id, service = %call.service, "a governed call is held for its owner's approval");
            Some(RoleGate::Answer(
                Json(pending(id, &call_id)).into_response(),
            ))
        },
        Settlement::Refuse(reason, message) => {
            let refused = Settled {
                service: call.service,
                tool: call.tool.as_str(),
                policy: if reason == "governance_unavailable" {
                    GOVERNANCE_POLICY
                } else {
                    HELD_CALL_POLICY
                },
                detail: reason.to_owned(),
            };
            record_refusal(ctx, caller, &refused).await;
            Some(answer(id, reason, &message))
        },
    }
}
