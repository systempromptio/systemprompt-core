//! `POST /v1/fetch`: one GET the instance makes for its caller.
//!
//! A role confined to the instance as its only network destination has its
//! engine's `fetch` tool send the URL here instead of opening the page
//! itself. The route authenticates exactly like `/messages` (bridge JWT,
//! OAuth JWT or API key through [`authenticate`]), so the request is made as
//! the session's own user, under the gateway traffic rate scope its mount
//! gives it; the fetch itself is [`fetch_page`] under the instance's
//! outbound policy. Each relayed fetch is logged with the caller's trace,
//! user and session, which also go on the response for the access log. The
//! answer is a [`RelayedFetchReply`]: a refused destination or a failed
//! request is still a `200` carrying its reason, and only a credential,
//! body or service failure is answered as a gateway rejection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use systemprompt_extension::router::read_body_bounded;
use systemprompt_gateway::page_fetch::{PageFetchPolicy, fetch_page, page_client};
use systemprompt_gateway::surface::GatewayLogIdentity;
use systemprompt_models::net::{BUFFERED_BODY_LIMIT_BYTES, RelayedFetchReply, RelayedFetchRequest};
use systemprompt_security::extraction::extract_credential;

use super::messages::auth::{AuthInputs, AuthedPrincipal, authenticate};
use super::messages::error::RejectionError;
use crate::http::state::GatewayHttpState;

const USER_AGENT: &str = concat!("systemprompt/", env!("CARGO_PKG_VERSION"));

pub async fn handle(state: GatewayHttpState, request: Request<Body>) -> Response<Body> {
    match relay(&state, request).await {
        Ok((authed, reply)) => {
            let mut response = axum::Json(reply).into_response();
            response.extensions_mut().insert(GatewayLogIdentity {
                user: authed.user_id().clone(),
                session: authed.session_id().clone(),
                trace: authed.trace_id().clone(),
            });
            response
        },
        Err(rejection) => rejection.into_response(),
    }
}

async fn relay(
    state: &GatewayHttpState,
    request: Request<Body>,
) -> Result<(AuthedPrincipal, RelayedFetchReply), RejectionError> {
    let enabled = state
        .host
        .services
        .config()
        .gateway_config()
        .is_some_and(|g| g.enabled);
    if !enabled {
        return Err(RejectionError::client(
            StatusCode::NOT_FOUND,
            "Gateway not enabled",
        ));
    }
    let credential = extract_credential(request.headers()).ok_or_else(|| {
        RejectionError::unauthenticated("Missing Authorization or x-api-key credential")
    })?;
    let authed = authenticate(
        &credential,
        AuthInputs {
            header_session: None,
            headers: request.headers(),
            providers: &state.repos.subject_providers,
            state,
        },
    )
    .await?;
    let body = read_body_bounded(request.into_body(), BUFFERED_BODY_LIMIT_BYTES)
        .await
        .map_err(|error| RejectionError::invalid(StatusCode::BAD_REQUEST, error))?;
    let asked: RelayedFetchRequest = serde_json::from_slice(&body)
        .map_err(|error| RejectionError::invalid(StatusCode::BAD_REQUEST, error))?;
    let client = page_client(&PageFetchPolicy::from_env(USER_AGENT)).map_err(|error| {
        RejectionError::server(
            StatusCode::INTERNAL_SERVER_ERROR,
            "the fetch client could not be built",
        )
        .with_cause(error)
    })?;
    let reply = fetch_page(&client, &asked).await;
    tracing::info!(
        trace_id = %authed.trace_id(),
        user_id = %authed.user_id(),
        session_id = %authed.session_id(),
        host = reqwest::Url::parse(&asked.url)
            .ok()
            .as_ref()
            .and_then(reqwest::Url::host_str)
            .unwrap_or(""),
        outcome = outcome(&reply),
        "Gateway fetch relayed",
    );
    Ok((authed, reply))
}

const fn outcome(reply: &RelayedFetchReply) -> &'static str {
    match reply {
        RelayedFetchReply::Page { .. } => "page",
        RelayedFetchReply::Redirect { .. } => "redirect",
        RelayedFetchReply::Refused { .. } => "refused",
        RelayedFetchReply::Failed { .. } => "failed",
    }
}
