//! The role hold a route set selects with `ProtectionLayer::RoleHold`: a
//! remote role's write reaches only the routes its owner can be asked about.
//!
//! A remote role's credential (caller purpose `remote-session:<context id>`)
//! sends a write (any method but `GET` and `HEAD`) to a route
//! [`refuse_unmapped`] guards only when the route's template, relative to
//! `/api/v1/documents`, is one of the writes the document routes hold for its
//! owner ([`MAPPED`]) or the held-write check ([`ROLE_PROBES`]); any other role
//! write is refused `403` [`NOT_HOLDABLE`] before its handler.
//! [`refuse_role_writes`] refuses every role write, for routers that map none.
//! Reads pass, and so does every request of any other caller. The match reads
//! the request's `MatchedPath`, so the guard sits inside the router as a route
//! layer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{MatchedPath, Request};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_models::api::ApiError;
use systemprompt_models::sessions::is_role_purpose;
use systemprompt_models::{ApiPaths, RequestContext};

use super::ApiHttpError;

pub const MAPPED: [(&str, &str); 5] = [
    ("POST", "/"),
    ("PATCH", "/{id}"),
    ("DELETE", "/{id}"),
    ("POST", "/{id}/edits"),
    ("POST", "/{id}/comments"),
];

pub const ROLE_PROBES: [(&str, &str); 1] = [("POST", "/held-writes/check")];

pub const NOT_HOLDABLE: &str = "write_not_holdable";

#[must_use]
pub fn is_role_request(req_ctx: &RequestContext) -> bool {
    req_ctx.caller_purpose().is_some_and(is_role_purpose)
}

#[must_use]
pub fn is_mapped(method: &Method, matched: &str) -> bool {
    let route = matched.strip_prefix(ApiPaths::DOCUMENTS).unwrap_or(matched);
    let route = if route.is_empty() { "/" } else { route };
    MAPPED
        .iter()
        .chain(ROLE_PROBES.iter())
        .any(|(verb, mapped)| method.as_str() == *verb && route == *mapped)
}

fn role_write(request: &Request) -> bool {
    !matches!(*request.method(), Method::GET | Method::HEAD)
        && request
            .extensions()
            .get::<RequestContext>()
            .is_some_and(is_role_request)
}

fn unmapped_refusal() -> Response {
    tracing::warn!(
        reason = NOT_HOLDABLE,
        "a remote role's Drive write was refused"
    );
    ApiHttpError::from(
        ApiError::forbidden(
            "a remote role may not send this write; only the Drive writes its owner can be asked about are held",
        )
        .with_error_key(NOT_HOLDABLE),
    )
    .into_response()
}

pub async fn refuse_unmapped(request: Request, next: Next) -> Response {
    let mapped = request
        .extensions()
        .get::<MatchedPath>()
        .is_some_and(|matched| is_mapped(request.method(), matched.as_str()));
    if role_write(&request) && !mapped {
        return unmapped_refusal();
    }
    next.run(request).await
}

pub async fn refuse_role_writes(request: Request, next: Next) -> Response {
    if role_write(&request) {
        return unmapped_refusal();
    }
    next.run(request).await
}
