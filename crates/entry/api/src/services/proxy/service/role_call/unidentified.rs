//! A managed MCP server's request with no caller, or an anonymous one.
//!
//! A server whose OAuth is not required can be reached with no authenticated
//! caller. Such a request is not governed as anyone: its `tools/call` (alone
//! or in a batch, or naming no valid tool) is refused `caller_unidentified`
//! before the server and opens no held call, an unreadable body is refused,
//! and its other frames pass as they were read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::body::Body;
use axum::extract::Request;
use axum::http::Method;
use systemprompt_identifiers::ServiceName;

use super::super::super::backend::ProxyError;
use super::frame::{RoleFrame, classify_any};
use super::{RoleGate, answer, forward_judged, read_posted, unreadable};

pub(super) const UNIDENTIFIED: &str = "caller_unidentified";

pub(super) async fn govern_unidentified(
    service: &ServiceName,
    request: Request<Body>,
) -> Result<RoleGate, ProxyError> {
    if request.method() != Method::POST {
        return Ok(RoleGate::Forward(request));
    }
    let (parts, frame) = read_posted(request).await?;
    let Some(frame) = frame else {
        return Ok(unreadable());
    };
    Ok(match classify_any(&frame) {
        RoleFrame::Pass => forward_judged(parts, &frame, service),
        RoleFrame::Unreadable => unreadable(),
        RoleFrame::NotAllowed { id, .. }
        | RoleFrame::InvalidName { id, .. }
        | RoleFrame::Call { id, .. } => answer(
            &id,
            UNIDENTIFIED,
            "a governed tools/call needs an authenticated caller",
        ),
    })
}
