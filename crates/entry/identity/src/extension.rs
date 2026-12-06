//! [`IdentityHttpExtension`] (`identity-http`): the identity HTTP surface.
//!
//! With `http` it contributes the OAuth route sets at `/api/v1/core/oauth`
//! (public, authenticated with the file-managed client-write refusal, and
//! `/revoke` with the UI-session context), the SSO set at
//! `/api/v1/core/sso`, the session set at `/api/v1/core/users` and the
//! passkey-link page, the admin API-key set at `/api/v1/admin/api-keys`, the
//! JWKS and app association documents at the web root, and the bridge
//! credential exchange as a gateway declaration at its own
//! `/auth/bridge/*` prefixes (see [`crate::http`]), each with the policy,
//! context, rate scope and role group its reference shape lists. It
//! contributes the open
//! [`DynIdentitySurface`](systemprompt_oauth_issuance::surface::DynIdentitySurface)
//! the API builds the OAuth discovery documents from, and provides sealed the
//! [`IdentityHttpRepositories`](crate::http::IdentityHttpRepositories) and
//! the [`IdentityHttpHost`](crate::http::IdentityHttpHost) those routes read.
//! The routes read the oauth member's sealed `Arc<OAuthRepositories>`,
//! conferred on `identity-http` under the `identity-oauth-repositories` row,
//! when the API mounts them; a child host holds none (no at-rest pepper) and
//! never mounts them, so the member declares no boot-time requirement on it.
//! It declares the oauth member as a dependency (`depends_on`): with oauth
//! disabled or removed the composition withholds `identity-http` too and
//! reports it withheld.
//!
//! The member is its own capability unit (facade feature `identity`), not part
//! of the kernel: a profile that disables `identity-http` serves no OAuth, SSO,
//! `/api/v1/core/users` or `/api/v1/admin/api-keys` route (404), no bridge
//! credential exchange, no OAuth discovery document, no JWKS document and no
//! app association document, while the kernel keeps authenticating requests
//! through the users member's request authenticator and minting the anonymous
//! session cookie.
//!
//! With `cli` it contributes the `admin users` (grant
//! `config-plane-writer` for the identity plane), `admin keys` and
//! `admin bridge` (grant `signing-keys`) command groups; their commands read
//! the values conferred on `identity-http` through the owner-scoped command
//! resolver. A profile that disables `identity-http` serves none of them.
//!
//! | profile disables | identity routes |
//! |---|---|
//! | `identity-http` | 404 (not mounted) |
//! | `oauth` | 404 (not mounted): `identity-http` is withheld with it and reported at boot |
//! | `identity` | refused at admission unless `identity-http` is disabled with it: the member requires the SSO slot's built providers |
//! | `users` | boot refused (`users` is a required member) |
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::prelude::*;

pub const IDENTITY_HTTP_EXTENSION: &str = "identity-http";

/// The member that contributes the identity HTTP surface.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdentityHttpExtension;

impl Extension for IdentityHttpExtension {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: IDENTITY_HTTP_EXTENSION,
            name: "Identity HTTP",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    #[cfg_attr(
        not(any(feature = "http", feature = "cli")),
        expect(
            unused_variables,
            reason = "the member contributes only with the http or cli feature"
        )
    )]
    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        #[cfg(any(feature = "http", feature = "cli"))]
        c.depends_on::<systemprompt_oauth::OauthExtension>();
        #[cfg(feature = "http")]
        surface::contribute(c);
        #[cfg(feature = "cli")]
        commands::contribute(c);
        Ok(())
    }
}

#[cfg(feature = "http")]
mod surface {
    use std::sync::Arc;

    use systemprompt_database::DbPool;
    use systemprompt_extension::prelude::*;
    use systemprompt_manifest::Config;
    use systemprompt_oauth::services::WebAuthnConfig;
    use systemprompt_oauth_issuance::contract::SsoProviders;
    use systemprompt_oauth_issuance::surface::{DynIdentitySurface, IdentityConfigView};
    use systemprompt_traits::{AnalyticsProvider, DynUserProvider, McpRegistryProvider};
    use systemprompt_users::UserRepository;

    use crate::http::admin_keys::api_keys_routes;
    use crate::http::bridge::bridge_auth_routes;
    use crate::http::oauth::{authenticated_routes, public_routes, revocation_routes};
    use crate::http::sso::sso_routes;
    use crate::http::users::sessions_routes;
    use crate::http::wellknown::wellknown_document_routes;
    use crate::http::{
        IdentityHttpHost, IdentityHttpRepositories, IdentityHttpSurface, passkey_page_routes,
    };

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.provide(
            |_r: &Resolved<'_>| -> Result<DynIdentitySurface, ProvideError> {
                Ok(Arc::new(IdentityHttpSurface))
            },
        )
        .provide_sealed(repositories)
        .provide_sealed_after_governance(host)
        .requires::<Arc<SsoProviders>>()
        .routes(public_routes())
        .routes(authenticated_routes())
        .routes(revocation_routes())
        .routes(sso_routes())
        .routes(sessions_routes())
        .routes(passkey_page_routes())
        .routes(api_keys_routes())
        .routes(wellknown_document_routes())
        .gateway_route(bridge_auth_routes());
    }

    fn host(r: &Resolved<'_>) -> Result<Arc<IdentityHttpHost>, ProvideError> {
        let analytics = r.optional::<Arc<dyn AnalyticsProvider>>();
        let users = r.optional::<DynUserProvider>();
        let (Some(analytics), Some(users)) = (analytics.clone(), users.clone()) else {
            tracing::warn!(
                analytics = analytics.is_some(),
                users = users.is_some(),
                "identity-http host withheld"
            );
            return Err(ProvideError::Withheld);
        };
        let core = r.get::<Arc<Config>>()?;
        let config = Arc::new(IdentityConfigView::of(&core));
        if r.optional::<Arc<dyn McpRegistryProvider>>().is_none() {
            tracing::info!("No MCP registry; authorization requests naming a resource are refused");
        }
        if let Err(e) = WebAuthnConfig::new(&config.api_external_url, &config.sitename) {
            tracing::warn!(error = %e, "WebAuthn is not configured; passkey routes will refuse");
        }
        Ok(Arc::new(IdentityHttpHost {
            config,
            analytics,
            users,
            sso: r.get::<Arc<SsoProviders>>()?,
        }))
    }

    fn repositories(r: &Resolved<'_>) -> Result<Arc<IdentityHttpRepositories>, ProvideError> {
        let db = r.get::<DbPool>()?;
        Ok(Arc::new(IdentityHttpRepositories {
            users: Arc::new(UserRepository::new(&db)),
        }))
    }
}

#[cfg(feature = "cli")]
mod commands {
    use systemprompt_extension::cli::{
        CommandClaim, CommandDecl, GrantedPlane, KernelGrant, parents,
    };
    use systemprompt_extension::prelude::*;

    use crate::cli::bridge::BridgeCommands;
    use crate::cli::keys::KeysCommands;
    use crate::cli::users::UsersCommands;

    const DIRECT_PRESERVING: &[CommandClaim] =
        &[CommandClaim::DirectDatabase, CommandClaim::PreservesData];
    const PRESERVING: &[CommandClaim] = &[CommandClaim::PreservesData];

    pub(super) fn contribute(c: &mut Contributions<'_>) {
        c.command(
            CommandDecl::group_under::<parents::Admin, UsersCommands>()
                .requesting(&[KernelGrant::ConfigPlaneWriter(GrantedPlane::Identity)])
                .claiming(DIRECT_PRESERVING),
        )
        .command(
            CommandDecl::group_under::<parents::Admin, KeysCommands>()
                .requesting(&[KernelGrant::SigningKeys])
                .claiming(PRESERVING),
        )
        .command(
            CommandDecl::group_under::<parents::Admin, BridgeCommands>()
                .requesting(&[KernelGrant::SigningKeys])
                .claiming(PRESERVING),
        );
    }
}
