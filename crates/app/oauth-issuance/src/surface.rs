//! The identity HTTP surface contract.
//!
//! The `identity-http` member contributes an [`IdentitySurface`]: one builder
//! the API mount calls with the kernel resolution scoped to `identity-http`,
//! for the routers the API still mounts with its own layering (the OAuth
//! discovery documents, the admin API-key routes and the bridge credential
//! exchange). The member's OAuth, SSO, session and passkey-link routes are its
//! own route sets.
//!
//! The scoped resolution serves the open state and the sealed values conferred
//! on `identity-http` (the token authority, the signing keys and the users
//! member's sign-in session view) and the member's own sealed values, nothing
//! else sealed. [`IdentityConfigView`] is the runtime-configuration facts the
//! identity routes read, never the whole configuration.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Router;
use ipnet::IpNet;
use systemprompt_extension::prelude::{MissingDependency, Resolved};
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::{AuthorizeConfig, TrustedIssuer, UiSessionConfig};
use systemprompt_models::auth::{IssuablePurposes, JwtAudience};

/// Builds the identity routers the API mounts with its own layering from the
/// `identity-http` scoped resolution.
pub trait IdentitySurface: Send + Sync + std::fmt::Debug {
    fn build(&self, resolved: &Resolved<'_>) -> Result<IdentityRoutes, IdentitySurfaceError>;
}

pub type DynIdentitySurface = Arc<dyn IdentitySurface>;

/// The runtime-configuration facts the identity surface reads.
///
/// They are the external URL and site name (`WebAuthn` relying party, SSO
/// redirects, the session cookie and the bridge token endpoint), the server URL
/// (RFC 7592 client configuration URIs), the JWT issuer, audiences and token
/// lifetimes, the resource audiences, trusted issuers and ID-JAG lifetime token
/// exchange checks, the trusted proxies, the registration and discovery
/// switches, the login page and authorize policy, and the API-key lifetime cap.
#[derive(Debug, Clone)]
pub struct IdentityConfigView {
    pub sitename: String,
    pub api_external_url: String,
    pub api_server_url: String,
    pub jwt_issuer: String,
    pub jwt_audiences: Vec<JwtAudience>,
    pub jwt_access_token_expiration: i64,
    pub jwt_refresh_token_expiration: i64,
    pub allowed_resource_audiences: Vec<String>,
    pub trusted_issuers: Vec<TrustedIssuer>,
    pub id_jag_ttl_secs: i64,
    pub trusted_proxies: Vec<IpNet>,
    pub allow_registration: bool,
    pub allow_dynamic_client_registration: bool,
    pub login_page_url: Option<String>,
    pub authorize: AuthorizeConfig,
    pub ui_session: UiSessionConfig,
    pub api_key_max_lifetime_days: Option<u32>,
    pub api_key_issuable_purposes: IssuablePurposes,
}

impl IdentityConfigView {
    #[must_use]
    pub fn of(config: &Config) -> Self {
        Self {
            sitename: config.sitename.clone(),
            api_external_url: config.api_external_url.clone(),
            api_server_url: config.api_server_url.clone(),
            jwt_issuer: config.jwt_issuer.clone(),
            jwt_audiences: config.jwt_audiences.clone(),
            jwt_access_token_expiration: config.jwt_access_token_expiration,
            jwt_refresh_token_expiration: config.jwt_refresh_token_expiration,
            allowed_resource_audiences: config.allowed_resource_audiences.clone(),
            trusted_issuers: config.trusted_issuers.clone(),
            id_jag_ttl_secs: config.id_jag_ttl_secs,
            trusted_proxies: config.trusted_proxies.clone(),
            allow_registration: config.allow_registration,
            allow_dynamic_client_registration: config.allow_dynamic_client_registration,
            login_page_url: config.login_page_url.clone(),
            authorize: config.authorize,
            ui_session: config.ui_session,
            api_key_max_lifetime_days: config.api_key_max_lifetime_days,
            api_key_issuable_purposes: config.api_key_issuable_purposes.clone(),
        }
    }
}

/// What an [`IdentitySurface`] builds, each router still to be protected and
/// mounted by the API.
#[derive(Debug)]
pub struct IdentityRoutes {
    pub wellknown: Router,
    pub api_keys: Router,
    pub bridge_auth: Router,
}

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum IdentitySurfaceError {
    #[error(transparent)]
    Resolve(#[from] MissingDependency),
}
