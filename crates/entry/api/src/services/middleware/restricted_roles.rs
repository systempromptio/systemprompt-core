//! The gate that holds an account with a restricted role to its listed routes.
//!
//! The profile's `security.restricted_roles` names roles and, for each, the
//! routes an account holding it reaches
//! ([`RestrictedRoles`]). Every other route answers it `403`, whatever serves
//! the route: the kernel, a core member, an install member, the gateway, the
//! agent and MCP proxies, a WebSocket upgrade. An account that also holds
//! `admin` is not confined. With no restricted role declared the gate is not
//! mounted and no request pays for it.
//!
//! # Where it sits
//!
//! The route tree's assembly layers it once over the whole router after every
//! route is placed (`finish_router`), so a route added to any member, or to the
//! kernel, is behind it without being told. It is inside the CORS,
//! per-address-limit and IP-ban layers and outside every route's own
//! authentication, rate limit and body limit. A path under `/api` or `/v1`
//! with a trailing slash is redirected before it and judged when it comes back.
//!
//! Static content is merged after that, and is the one thing a confined
//! account reads off its list, so that the public website still opens for a
//! person who is signed in. [`RestrictedRoleGate::over_statics`] lets a request
//! by only when it is certain to be answered as any visitor's would be: a
//! `GET` or `HEAD` of an unambiguous path, outside the API's path families,
//! that the site-auth declaration (if a member makes one) opens without a
//! session. Such an answer is a file of the web dist or the public file store,
//! neither of which reads the caller. Anything else that reaches the static
//! router is judged like a route, and so is every request the site fallback
//! (an install's own service) would answer, since what it serves is not known.
//!
//! # Whom it judges
//!
//! Every credential the request carries
//! ([`carried_credentials`](systemprompt_security::extraction::carried_credentials)),
//! not the one the route will read: one that belongs to a confined account
//! confines the request, whatever accompanies it. A signed token names its
//! account by its subject, for whatever audience it was minted (a web session,
//! a UI session, a bridge or device token, an MCP hop, a document link). An API
//! key, an enrolled device's credential and a relay credential are looked up by
//! the member that issues them. The account's roles are then read from its
//! user row, through the request authenticator's short-lived cache, so a role
//! added or removed applies to tokens already minted within that cache's
//! lifetime (30 seconds). A credential that does not verify, or whose account
//! is gone or not active, confines nothing: the route's own authentication
//! refuses it. When an account or its roles cannot be read the request is
//! refused with `503`. A request with no credential reads nothing.
//!
//! A credential inside a request body (a refresh token, an exchange code, a
//! client secret) is not judged here. What it is exchanged for is.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use axum::extract::{MatchedPath, OriginalUri, Request};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;
use systemprompt_extension::SiteAuthConfig;
use systemprompt_extension::router::{
    DynCredentialAccounts, DynDeviceCredentials, DynGatewayKeyPurposes,
};
use systemprompt_identifiers::headers::{DEVICE_CREDENTIAL_MAX_LEN, DEVICE_CREDENTIAL_PREFIX};
use systemprompt_identifiers::{JwtToken, UserId};
use systemprompt_manifest::profile::RestrictedRoles;
use systemprompt_models::api::ApiError;
use systemprompt_models::auth::{API_KEY_PREFIX, DynRequestAuthenticator};
use systemprompt_models::execution::context::ContextExtractionError;
use systemprompt_security::extraction::carried_credentials;
use systemprompt_traits::BoxedSource;

use super::site_auth::requires_session;
use crate::error::ApiHttpError;
use crate::services::static_content::is_api_path;

pub const RESTRICTED_ROLE_KEY: &str = "restricted_role";

const MAX_CREDENTIALS: usize = 16;
const UNREADABLE: &str = "the credential's account cannot be read";

#[derive(Debug, thiserror::Error)]
#[error("no API-key account lookup is composed")]
struct NoKeyAccounts;

/// The restricted roles in force and what the gate reads an account with.
#[derive(Clone)]
pub struct RestrictedRoleGate {
    pub roles: Arc<RestrictedRoles>,
    pub authenticator: DynRequestAuthenticator,
    pub keys: Option<DynGatewayKeyPurposes>,
    pub devices: Option<DynDeviceCredentials>,
    pub accounts: Option<DynCredentialAccounts>,
}

impl std::fmt::Debug for RestrictedRoleGate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RestrictedRoleGate")
            .field("roles", &self.roles)
            .field("keys", &self.keys.is_some())
            .field("devices", &self.devices.is_some())
            .field("accounts", &self.accounts.is_some())
            .finish_non_exhaustive()
    }
}

struct Asked {
    method: Method,
    path: String,
    route: Option<String>,
}

impl Asked {
    fn of(request: &Request) -> Self {
        Self {
            method: request.method().clone(),
            path: original_path(request).to_owned(),
            route: request
                .extensions()
                .get::<MatchedPath>()
                .map(|matched| matched.as_str().to_owned()),
        }
    }
}

impl RestrictedRoleGate {
    #[must_use]
    pub fn over(gate: Option<&Self>, router: Router) -> Router {
        let Some(gate) = gate.cloned() else {
            return router;
        };
        router.layer(axum::middleware::from_fn(
            move |request: Request, next: Next| gate.clone().judge(request, next),
        ))
    }

    #[must_use]
    pub fn over_statics(
        gate: Option<&Self>,
        site_auth: Option<SiteAuthConfig>,
        router: Router,
    ) -> Router {
        let Some(gate) = gate.cloned() else {
            return router;
        };
        router.layer(axum::middleware::from_fn(
            move |request: Request, next: Next| {
                let gate = gate.clone();
                async move {
                    if answers_any_visitor(&request, site_auth.as_ref()) {
                        next.run(request).await
                    } else {
                        gate.judge(request, next).await
                    }
                }
            },
        ))
    }

    async fn judge(self, request: Request, next: Next) -> Response {
        let credentials = carried_credentials(request.headers(), request.uri());
        if credentials.is_empty() {
            return next.run(request).await;
        }
        let asked = Asked::of(&request);
        match self.permits(&credentials, &asked).await {
            Ok(()) => next.run(request).await,
            Err(refusal) => refusal.into_response(),
        }
    }

    async fn permits(&self, credentials: &[String], asked: &Asked) -> Result<(), ApiHttpError> {
        if credentials.len() > MAX_CREDENTIALS {
            return Err(ApiHttpError::bad_request(
                "the request carries too many credentials",
            ));
        }
        for credential in credentials {
            let Some(user) = self.account_of(credential).await? else {
                continue;
            };
            let Some(roles) = self.roles_of(&user).await? else {
                continue;
            };
            if self.roles.confines(&roles)
                && !self.roles.admits(
                    &roles,
                    asked.method.as_str(),
                    &asked.path,
                    asked.route.as_deref(),
                )
            {
                tracing::warn!(
                    user_id = %user,
                    method = %asked.method,
                    path = %asked.path,
                    "an account with a restricted role was refused outside its routes"
                );
                return Err(ApiHttpError::from(
                    ApiError::forbidden("this account does not reach this route")
                        .with_error_key(RESTRICTED_ROLE_KEY),
                ));
            }
        }
        Ok(())
    }

    async fn account_of(&self, credential: &str) -> Result<Option<UserId>, ApiHttpError> {
        if credential.starts_with(API_KEY_PREFIX) {
            let keys = self
                .keys
                .as_ref()
                .ok_or_else(|| unreadable(NoKeyAccounts))?;
            return keys.account_of(credential).await.map_err(unreadable);
        }
        if credential.starts_with(DEVICE_CREDENTIAL_PREFIX) {
            return match &self.devices {
                Some(devices) if credential.len() <= DEVICE_CREDENTIAL_MAX_LEN => devices
                    .verify_device(credential)
                    .await
                    .map(|device| device.map(|device| device.consumer_id))
                    .map_err(unreadable),
                _ => Ok(None),
            };
        }
        if let Some(user) = self
            .authenticator
            .signed_subject(&JwtToken::new(credential))
        {
            return Ok(Some(user));
        }
        match &self.accounts {
            Some(accounts) => accounts.account_of(credential).await.map_err(unreadable),
            None => Ok(None),
        }
    }

    async fn roles_of(&self, user: &UserId) -> Result<Option<Vec<String>>, ApiHttpError> {
        match self.authenticator.load_user(user, "restricted roles").await {
            Ok(user) => Ok(Some(user.roles)),
            Err(ContextExtractionError::UserNotFound { .. }) => Ok(None),
            Err(error) => Err(unreadable(error)),
        }
    }
}

fn unreadable(source: impl Into<BoxedSource>) -> ApiHttpError {
    ApiHttpError::from(ApiError::service_unavailable(UNREADABLE).with_source(source))
}

fn original_path(request: &Request) -> &str {
    request
        .extensions()
        .get::<OriginalUri>()
        .map_or_else(|| request.uri().path(), |original| original.path())
}

fn answers_any_visitor(request: &Request, site_auth: Option<&SiteAuthConfig>) -> bool {
    let path = original_path(request);
    matches!(*request.method(), Method::GET | Method::HEAD)
        && RestrictedRoles::is_unambiguous(path)
        && !is_api_path(path)
        && !site_auth.is_some_and(|config| requires_session(config, path, false))
}
