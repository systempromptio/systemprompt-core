//! The RFC 9470 recent sign-in check the API mount applies innermost on a
//! route that selects [`StepUp::RecentSignIn`](super::StepUp).
//!
//! A person's UI session whose sign-in is older than the window's
//! [`UiSessionConfig::step_up_max_age_secs`] is answered `401` with
//! `WWW-Authenticate: Bearer error="insufficient_user_authentication"` and that
//! `max_age`, so its client sends the person through the sign-in again. A
//! browser session and an agent pass through: the browser session is bound to
//! the site's own pages and an agent is governed by its own policy. A request
//! that carries no authenticated context is refused `401`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Request, State};
use axum::http::{HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_manifest::profile::UiSessionConfig;
use systemprompt_models::RequestContext;

use super::ApiHttpError;

pub async fn require_recent_sign_in(
    State(ui_session): State<UiSessionConfig>,
    request: Request,
    next: Next,
) -> Response {
    let Some(ctx) = request.extensions().get::<RequestContext>() else {
        return ApiHttpError::unauthorized("the request carries no authenticated context")
            .into_response();
    };
    if let Some(auth_time) = ctx.ui_session_auth_time()
        && ui_session.step_up_required(auth_time, chrono::Utc::now().timestamp())
    {
        return insufficient_user_authentication(ui_session.step_up_max_age_secs);
    }
    next.run(request).await
}

fn insufficient_user_authentication(max_age_secs: i64) -> Response {
    let mut response =
        ApiHttpError::unauthorized("this action needs a sign-in no older than the step-up window")
            .into_response();
    let challenge = format!(
        "Bearer error=\"insufficient_user_authentication\", error_description=\"A more recent \
         authentication is required\", max_age={max_age_secs}"
    );
    if let Ok(value) = HeaderValue::from_str(&challenge) {
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, value);
    }
    response
}
