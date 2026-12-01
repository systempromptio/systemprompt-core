//! Enforcement of the per-route [`AuthzPolicy`].
//!
//! Authentication (the `RouterExt::with_auth` extension) builds a
//! [`RequestContext`]; [`authz_gate`] then decides whether that caller may
//! reach the route group at all. The policy type is declared in
//! `systemprompt_extension::authz` so a route declaration in any crate can
//! name it; this gate is its one enforcement point.
//!
//! Attaching the auth middleware to a route group is only possible via
//! `with_auth`, which *requires* an [`AuthzPolicy`]: omitting the policy is a
//! compile error.
//!
//! A caller holding a remote role's purpose-bound credential is refused here
//! on every route outside [`role_reach::ROLE_ROUTES`](super::role_reach),
//! matched by method and route template, before its caller type is considered.
//!
//! One route group authenticates by bespoke means and deliberately does not
//! use `with_auth`: the AI gateway (`/v1/messages`, its own credential
//! extraction accepting `x-api-key`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::error::ApiHttpError;
use axum::extract::{OriginalUri, Request};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_extension::AuthzPolicy;
use systemprompt_models::RequestContext;
use systemprompt_models::auth::UserType;
use systemprompt_models::sessions::is_role_purpose;

use super::role_reach::role_may_reach;

pub async fn authz_gate(policy: AuthzPolicy, request: Request, next: Next) -> Response {
    let context = request.extensions().get::<RequestContext>();
    let user_type = context.map_or(UserType::Anon, RequestContext::user_type);
    if context
        .and_then(RequestContext::caller_purpose)
        .is_some_and(is_role_purpose)
    {
        let path = request
            .extensions()
            .get::<OriginalUri>()
            .map_or_else(|| request.uri().path(), |original| original.path());
        if !role_may_reach(request.method(), path) {
            tracing::warn!(
                path,
                "a remote role's credential was refused outside its routes"
            );
            return ApiHttpError::forbidden("a remote role's credential does not reach this route")
                .into_response();
        }
    }

    if policy.permits(user_type) {
        next.run(request).await
    } else {
        ApiHttpError::forbidden(format!(
            "caller type '{}' is not authorized for this route",
            user_type.as_str()
        ))
        .into_response()
    }
}
