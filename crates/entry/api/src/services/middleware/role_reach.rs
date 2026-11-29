//! The routes a remote role's credential reaches.
//!
//! A credential whose caller purpose is a remote role's
//! (`remote-session:<context id>`) is its owner's token bound to one
//! session. Two gates refuse it everywhere but the routes the role's own
//! client calls, whatever the owner's permissions, so a role cannot issue an
//! API key or a device credential, change its owner's profile or provider
//! keys, read another session or decide a held call.
//!
//! On the routes behind the authorization gate the role reaches
//! [`ROLE_ROUTES`]: the bridge discovery document, the governance hooks that
//! check its own tool calls, and health. The gateway surface (`/v1` and the
//! public gateway base) authenticates inside its handlers, outside that gate,
//! so the mount places [`role_gateway_gate`] over all of it: the role reaches
//! exactly [`ROLE_GATEWAY_ROUTES`], its sign-in exchange, the reads that name
//! its account, profile, manifest and model catalogue, and the inference
//! routes its engine calls. Anywhere else on the gateway every credential
//! the request carries (each value of `x-systemprompt-authorization`,
//! `Authorization` and `x-api-key`) is read for its purpose (a token's signed
//! claim, an API key's bound purpose) and the request is refused when any one
//! is a role's, so no second header can carry a role past the gate to a
//! handler that reads another; a key whose purpose cannot be read is refused
//! too. A request may carry two: a `kind: caller` client names its
//! systemprompt credential in `x-systemprompt-authorization` and keeps its
//! vendor key in `Authorization`. The session's ingest and control travel over the
//! role's standard streams, not HTTP.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use axum::extract::{OriginalUri, Request};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use systemprompt_extension::router::DynGatewayKeyPurposes;
use systemprompt_identifiers::JwtToken;
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::{API_KEY_PREFIX, DynRequestAuthenticator};
use systemprompt_models::modules::ApiPaths;
use systemprompt_models::sessions::is_role_purpose;
use systemprompt_security::extraction::presented_credentials;

use super::path_under;
use crate::error::ApiHttpError;

pub const ROLE_ROUTES: [&str; 4] = [
    ApiPaths::WELLKNOWN_BRIDGE,
    ApiPaths::PUBLIC_HOOKS,
    ApiPaths::HEALTH,
    ApiPaths::HEALTH_ROOT,
];

pub const GATEWAY_COUNT_TOKENS: &str = "/v1/messages/count_tokens";

pub const ROLE_GATEWAY_ROUTES: [&str; 10] = [
    ApiPaths::BRIDGE_AUTH_PAT,
    ApiPaths::BRIDGE_AUTH_CAPABILITIES,
    ApiPaths::BRIDGE_PUBKEY,
    ApiPaths::BRIDGE_WHOAMI,
    ApiPaths::BRIDGE_PROFILE,
    ApiPaths::BRIDGE_MANIFEST,
    ApiPaths::GATEWAY_MODELS,
    ApiPaths::GATEWAY_MESSAGES,
    GATEWAY_COUNT_TOKENS,
    ApiPaths::GATEWAY_CHAT_COMPLETIONS,
];

#[must_use]
pub fn role_may_reach(path: &str) -> bool {
    ROLE_ROUTES.iter().any(|route| path_under(path, route))
}

#[must_use]
pub fn role_may_reach_gateway(path: &str) -> bool {
    ROLE_GATEWAY_ROUTES.contains(&path)
}

/// What the gateway role gate reads a presented credential's purpose with.
#[derive(Clone, Debug)]
pub struct RoleGatewayGate {
    pub authenticator: DynRequestAuthenticator,
    pub key_purposes: Option<DynGatewayKeyPurposes>,
}

#[derive(Debug, thiserror::Error)]
#[error("no API-key purpose lookup is composed")]
struct NoKeyPurposes;

impl RoleGatewayGate {
    async fn purpose_of(&self, credential: &str) -> Result<Option<String>, ApiHttpError> {
        if !credential.starts_with(API_KEY_PREFIX) {
            return Ok(self
                .authenticator
                .signed_purpose(&JwtToken::new(credential)));
        }
        let keys = self.key_purposes.as_ref().ok_or_else(|| {
            ApiHttpError::from(
                ApiError::service_unavailable("the credential's purpose cannot be read")
                    .with_source(NoKeyPurposes),
            )
        })?;
        keys.purpose_of(credential).await.map_err(|source| {
            ApiHttpError::from(
                ApiError::service_unavailable("the credential's purpose cannot be read")
                    .with_source(source),
            )
        })
    }
}

async fn refuse_role(gate: RoleGatewayGate, request: Request, next: Next) -> Response {
    let path = request
        .extensions()
        .get::<OriginalUri>()
        .map_or_else(|| request.uri().path(), |original| original.path())
        .to_owned();
    if role_may_reach_gateway(&path) {
        return next.run(request).await;
    }
    for credential in presented_credentials(request.headers()) {
        match gate.purpose_of(&credential).await {
            Ok(Some(purpose)) if is_role_purpose(&purpose) => {
                tracing::warn!(
                    path,
                    "a remote role's credential was refused outside its gateway routes"
                );
                return ApiHttpError::forbidden(
                    "a remote role's credential does not reach this route",
                )
                .into_response();
            },
            Ok(_) => {},
            Err(error) => return error.into_response(),
        }
    }
    next.run(request).await
}

pub fn role_gateway_gate(router: Router, gate: &RoleGatewayGate) -> Router {
    let gate = gate.clone();
    router.layer(axum::middleware::from_fn(move |request, next| {
        refuse_role(gate.clone(), request, next)
    }))
}
