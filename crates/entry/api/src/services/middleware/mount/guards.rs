//! The primitives each `ProtectionLayer` is applied with.
//!
//! They are the site-auth gate over the static pages, the refusal of
//! file-managed client writes, the session cookie's same-origin scope, the
//! managed consumer's origin guard, the gateway role gate and the
//! restricted-role gate, absent while the profile restricts no role. The role
//! gate reads an API key's purpose only from the lookup provided by the member
//! the reservation table names as holder of the gateway root prefix; without
//! it, a request presenting an API key outside its role's routes is refused.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;
use systemprompt_extension::router::{
    DynCredentialAccounts, DynDeviceCredentials, DynGatewayKeyPurposes,
};
use systemprompt_extension::{SiteAuthConfig, SlotError};
use systemprompt_manifest::Config;
use systemprompt_models::ApiError;
use systemprompt_models::auth::DynRequestAuthenticator;
use systemprompt_oauth_issuance::IDENTITY_PLANE;
use systemprompt_provider_contracts::DependencyProvider;
use systemprompt_runtime::{AppContext, config_plane_set};
use systemprompt_security::http::cookie_scope_refusal;

use crate::error::ApiHttpError;
use crate::services::middleware::site_auth::{SiteAuthSession, site_auth_gate};
use crate::services::middleware::{RestrictedRoleGate, RoleGatewayGate};
use systemprompt_security::http::SessionCookie;

const CLIENTS_PATH: &str = "/clients";

const GATEWAY_ROOT_PREFIX: &str = "/";

/// The site-auth gate an extension's [`SiteAuthConfig`] installs over the
/// static pages.
#[derive(Clone)]
pub struct SiteAuthGuard {
    pub config: SiteAuthConfig,
    pub authenticator: DynRequestAuthenticator,
    pub cookie: SessionCookie,
}

impl std::fmt::Debug for SiteAuthGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SiteAuthGuard")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl SiteAuthGuard {
    pub fn from_context(ctx: &AppContext) -> Result<Option<Self>, SlotError> {
        let mut declared = ctx
            .admitted()
            .built()
            .members()
            .flat_map(|member| member.sink.site_auth());
        let config = declared.next().copied();
        let extra = declared.count();
        if extra > 0 {
            return Err(SlotError::MultipleEntries {
                slot: "site_auth",
                count: extra + 1,
            });
        }
        let Some(config) = config else {
            return Ok(None);
        };
        let authenticator = ctx
            .kernel()
            .state()
            .get::<DynRequestAuthenticator>()
            .cloned()
            .map_err(|missing| SlotError::Refused {
                slot: "site_auth",
                source: Box::new(missing),
            })?;
        Ok(Some(Self {
            config,
            authenticator,
            cookie: SessionCookie::for_external_url(
                &ctx.kernel()
                    .state()
                    .get::<Arc<Config>>()
                    .map_err(|missing| SlotError::Refused {
                        slot: "site_auth",
                        source: Box::new(missing),
                    })?
                    .api_external_url,
            ),
        }))
    }

    pub(super) async fn gate(self, request: Request, next: Next) -> Response {
        site_auth_gate(
            request,
            next,
            self.config,
            SiteAuthSession {
                authenticator: &self.authenticator,
                cookie: self.cookie,
            },
        )
        .await
    }
}

/// Refuses the client-management writes (`POST`/`PUT`/`DELETE` under
/// `/clients`) while the identity config plane is file-managed.
#[derive(Clone)]
pub struct ClientWritesGuard {
    ctx: AppContext,
}

impl std::fmt::Debug for ClientWritesGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientWritesGuard").finish_non_exhaustive()
    }
}

impl ClientWritesGuard {
    #[must_use]
    pub const fn new(ctx: AppContext) -> Self {
        Self { ctx }
    }

    pub(super) async fn refuse(self, request: Request, next: Next) -> Response {
        if request.uri().path().starts_with(CLIENTS_PATH) && !request.method().is_safe() {
            let config = match self.ctx.kernel().state().get::<Arc<Config>>() {
                Ok(config) => config,
                Err(missing) => return ApiHttpError::from(missing).into_response(),
            };
            let refused = config_plane_set(self.ctx.admitted(), config)
                .and_then(|planes| planes.writer(IDENTITY_PLANE).map(|_| ()));
            if let Err(error) = refused {
                return ApiHttpError::from(ApiError::from(error)).into_response();
            }
        }
        next.run(request).await
    }
}

pub(super) async fn same_origin_scope(request: Request, next: Next) -> Response {
    if let Some(refusal) = cookie_scope_refusal(&request) {
        return ApiHttpError::from(refusal).into_response();
    }
    next.run(request).await
}

/// The origin a cookie-bearing unsafe request to a managed consumer route
/// must come from: the origin of the API's external URL.
#[derive(Debug, Clone)]
pub struct ConsumerOriginGuard {
    expected: Option<Arc<str>>,
}

impl ConsumerOriginGuard {
    #[must_use]
    pub fn for_external_url(api_external_url: &str) -> Self {
        Self {
            expected: url::Url::parse(api_external_url)
                .ok()
                .map(|url| Arc::from(url.origin().ascii_serialization())),
        }
    }

    pub(super) async fn protect(self, request: Request, next: Next) -> Response {
        if !request.method().is_safe() && request.headers().contains_key(header::COOKIE) {
            let actual = request
                .headers()
                .get(header::ORIGIN)
                .and_then(|value| value.to_str().ok());
            if self.expected.is_none() || actual != self.expected.as_deref() {
                return (
                    StatusCode::FORBIDDEN,
                    "Same-origin browser request required",
                )
                    .into_response();
            }
        }
        let mut response = next.run(request).await;
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }
}

/// The primitives each `ProtectionLayer` is applied with.
#[derive(Clone, Default)]
pub struct ProtectionGuards {
    pub site_auth: Option<SiteAuthGuard>,
    pub client_writes: Option<ClientWritesGuard>,
    pub consumer_origin: Option<ConsumerOriginGuard>,
    pub gateway_role: Option<RoleGatewayGate>,
    pub restricted: Option<RestrictedRoleGate>,
}

impl std::fmt::Debug for ProtectionGuards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProtectionGuards")
            .field("site_auth", &self.site_auth)
            .field("client_writes", &self.client_writes)
            .field("consumer_origin", &self.consumer_origin)
            .field("gateway_role", &self.gateway_role)
            .field("restricted", &self.restricted)
            .finish()
    }
}

impl ProtectionGuards {
    pub fn from_context(ctx: &AppContext) -> Result<Self, SlotError> {
        let config = ctx
            .kernel()
            .state()
            .get::<Arc<Config>>()
            .map_err(|missing| SlotError::Refused {
                slot: "consumer_origin",
                source: Box::new(missing),
            })?;
        let gateway_role = gateway_role(ctx);
        Ok(Self {
            restricted: restricted_roles(ctx, config, gateway_role.as_ref())?,
            site_auth: SiteAuthGuard::from_context(ctx)?,
            client_writes: Some(ClientWritesGuard::new(ctx.clone())),
            consumer_origin: Some(ConsumerOriginGuard::for_external_url(
                &config.api_external_url,
            )),
            gateway_role,
        })
    }
}

#[derive(Debug, thiserror::Error)]
#[error("security.restricted_roles is set and no request authenticator is composed")]
struct NoAuthenticator;

fn restricted_roles(
    ctx: &AppContext,
    config: &Config,
    gateway: Option<&RoleGatewayGate>,
) -> Result<Option<RestrictedRoleGate>, SlotError> {
    if config.restricted_roles.is_empty() {
        return Ok(None);
    }
    let gateway = gateway.ok_or_else(|| SlotError::Refused {
        slot: "restricted_roles",
        source: Box::new(NoAuthenticator),
    })?;
    let state = ctx.kernel().state();
    Ok(Some(RestrictedRoleGate {
        roles: Arc::new(config.restricted_roles.clone()),
        authenticator: Arc::clone(&gateway.authenticator),
        keys: gateway.key_purposes.clone(),
        devices: state.find::<DynDeviceCredentials>().cloned(),
        accounts: state.find::<DynCredentialAccounts>().cloned(),
    }))
}

fn gateway_role(ctx: &AppContext) -> Option<RoleGatewayGate> {
    let state = ctx.kernel().state();
    let authenticator = Arc::clone(state.get::<DynRequestAuthenticator>().ok()?);
    let holder = ctx
        .admitted()
        .reservations()
        .gateway_prefix_owner(GATEWAY_ROOT_PREFIX);
    let held = matches!(
        state.provider_of::<DynGatewayKeyPurposes>(),
        Some(DependencyProvider::Extension(id)) if Some(id.as_str()) == holder
    );
    let key_purposes = state
        .find::<DynGatewayKeyPurposes>()
        .filter(|_| held)
        .cloned();
    Some(RoleGatewayGate {
        authenticator,
        key_purposes,
    })
}
