//! The middleware that runs every document and folder route as the actor
//! the request's credential proves.
//!
//! A first-party browser session is the person, and so is the UI session a
//! `person_ui` client holds; any other bearer token is an agent (see
//! [`systemprompt_documents::actor`]). The kernel's
//! `ProtectionLayer::SameOriginActorScope` applies the cookie refusals first;
//! a route set that selects it wraps each handler in [`act`], which runs the
//! handler as the actor. Behind the word a request always carries its context,
//! so [`act`]'s refusal of a request without one is never reached there.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::Request;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_documents::actor::request_actor;
use systemprompt_files::documents::agents::act_as;
use systemprompt_models::RequestContext;

use crate::http::error::ApiHttpError;

pub async fn act(request: Request, next: Next) -> Response {
    let Some(ctx) = request.extensions().get::<RequestContext>() else {
        return ApiHttpError::unauthorized("the request carries no authenticated context")
            .into_response();
    };
    let actor = request_actor(ctx);
    act_as(actor, next.run(request)).await
}
