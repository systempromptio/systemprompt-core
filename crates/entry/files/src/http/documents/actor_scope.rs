//! The middleware that runs every document and folder route as the actor
//! the request's credential proves.
//!
//! A first-party browser session is the person, and so is the UI session a
//! `person_ui` client holds; any other bearer token is an agent (see
//! [`systemprompt_documents::actor`]). [`scope`] first applies the cookie
//! refusals the kernel's `ProtectionLayer::SameOriginActorScope` applies
//! ([`cookie_scope_refusal`]: no context, a bearer-class cookie, a cross-site
//! cookie request), then [`act`] runs the rest of the chain as the actor. A
//! route set that selects the word wraps each handler in [`act`] alone.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_documents::actor::request_actor;
use systemprompt_files::documents::agents::act_as;
use systemprompt_models::RequestContext;
use systemprompt_security::http::cookie_scope_refusal;

use crate::http::error::ApiHttpError;

pub async fn scope(request: Request, next: Next) -> Response {
    if let Some(refusal) = cookie_scope_refusal(&request) {
        return ApiHttpError::from(refusal).into_response();
    }
    act(request, next).await
}

pub async fn act(request: Request, next: Next) -> Response {
    let Some(ctx) = request.extensions().get::<RequestContext>() else {
        return ApiHttpError::unauthorized("the request carries no authenticated context")
            .into_response();
    };
    let actor = request_actor(ctx);
    act_as(actor, next.run(request)).await
}
