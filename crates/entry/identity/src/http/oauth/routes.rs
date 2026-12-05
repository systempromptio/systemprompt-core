//! The OAuth route sets the `identity-http` member contributes at
//! `/api/v1/core/oauth`, each in the OAuth role group.
//!
//! [`public_routes`] is public with a public request context under the
//! `oauth_public` rate scope. [`authenticated_routes`] is behind the user gate
//! with a user request context under `oauth_auth`, and selects the
//! `RefuseFileManagedClientWrites` protection layer: while the `identity`
//! config plane is file-managed, client-management writes (`POST`/`PUT`/
//! `DELETE` under `/clients`) are refused with 409. [`revocation_routes`]
//! serves `/revoke` behind the user gate with the `UserUi` context, so a
//! `person_ui` client can sign its own grant out; it is the one OAuth route
//! that admits a person's UI session.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::http::Method;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSetBuilder, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, ProtectionLayer, RateBudget, RateLimit, RouteGroup,
};

use super::core::OAuthRouteState;
use super::{client, endpoints, health, webauthn};

const OAUTH_PUBLIC: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("oauth_public", RateBudget::OauthPublic),
        body: BodyLimit::Default,
    },
);

const OAUTH_USER: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::new("oauth_auth", RateBudget::OauthAuth),
        body: BodyLimit::Default,
    },
);

const OAUTH_REVOKE: RouteSpec = RouteSpec::new(
    AuthzPolicy::user(),
    ContextKind::UserUi,
    RouteLimits {
        rate: RateLimit::new("oauth_auth", RateBudget::OauthAuth),
        body: BodyLimit::Default,
    },
);

fn webauthn_routes(set: RouteSetBuilder<OAuthRouteState>) -> RouteSetBuilder<OAuthRouteState> {
    set.route(
        Method::GET,
        "/webauthn/complete",
        endpoints::webauthn_complete::handle_webauthn_complete,
        OAUTH_PUBLIC,
    )
    .route(
        Method::POST,
        "/webauthn/register/start",
        webauthn::register::start_register,
        OAUTH_PUBLIC,
    )
    .route(
        Method::POST,
        "/webauthn/register/finish",
        webauthn::register::finish_register,
        OAUTH_PUBLIC,
    )
    .route(
        Method::POST,
        "/webauthn/auth/start",
        webauthn::authenticate::start_auth,
        OAUTH_PUBLIC,
    )
    .route(
        Method::POST,
        "/webauthn/auth/finish",
        webauthn::authenticate::finish_auth,
        OAUTH_PUBLIC,
    )
    .route(
        Method::GET,
        "/webauthn/link/start",
        webauthn::link::start_link,
        OAUTH_PUBLIC,
    )
    .route(
        Method::POST,
        "/webauthn/link/finish",
        webauthn::link::finish_link,
        OAUTH_PUBLIC,
    )
}

#[must_use]
pub fn public_routes() -> RouteSet {
    webauthn_routes(
        RouteSet::at::<OAuthRouteState>(BasePath::Api(ApiBase::Oauth), RouteGroup::Oauth)
            .route(
                Method::GET,
                "/health",
                health::handle_health_api,
                OAUTH_PUBLIC,
            )
            .route(
                Method::POST,
                "/session",
                endpoints::anonymous::generate_anonymous_token,
                OAUTH_PUBLIC,
            )
            .route(
                Method::POST,
                "/token",
                endpoints::token::handle_token,
                OAUTH_PUBLIC,
            )
            .route(
                Method::GET,
                "/authorize",
                endpoints::authorize::handle_authorize_get,
                OAUTH_PUBLIC,
            )
            .route(
                Method::POST,
                "/authorize",
                endpoints::authorize::handle_authorize_post,
                OAUTH_PUBLIC,
            )
            .route(
                Method::POST,
                "/register",
                endpoints::register::register_client,
                OAUTH_PUBLIC,
            )
            .route(
                Method::GET,
                "/register/{client_id}",
                endpoints::client_config::get_client_configuration,
                OAUTH_PUBLIC,
            )
            .route(
                Method::PUT,
                "/register/{client_id}",
                endpoints::client_config::update_client_configuration,
                OAUTH_PUBLIC,
            )
            .route(
                Method::DELETE,
                "/register/{client_id}",
                endpoints::client_config::delete_client_configuration,
                OAUTH_PUBLIC,
            ),
    )
    .build()
}

#[must_use]
pub fn authenticated_routes() -> RouteSet {
    RouteSet::at::<OAuthRouteState>(BasePath::Api(ApiBase::Oauth), RouteGroup::Oauth)
        .layer(ProtectionLayer::RefuseFileManagedClientWrites)
        .route(
            Method::GET,
            "/clients",
            client::list::list_clients,
            OAUTH_USER,
        )
        .route(
            Method::POST,
            "/clients",
            client::create::create_client,
            OAUTH_USER,
        )
        .route(
            Method::GET,
            "/clients/{client_id}",
            client::get::get_client,
            OAUTH_USER,
        )
        .route(
            Method::PUT,
            "/clients/{client_id}",
            client::update::update_client,
            OAUTH_USER,
        )
        .route(
            Method::DELETE,
            "/clients/{client_id}",
            client::delete::delete_client,
            OAUTH_USER,
        )
        .route(
            Method::POST,
            "/introspect",
            endpoints::introspect::handle_introspect,
            OAUTH_USER,
        )
        .route(
            Method::POST,
            "/logout",
            endpoints::logout::handle_logout,
            OAUTH_USER,
        )
        .route(
            Method::GET,
            "/userinfo",
            endpoints::userinfo::handle_userinfo,
            OAUTH_USER,
        )
        .build()
}

#[must_use]
pub fn revocation_routes() -> RouteSet {
    RouteSet::at::<OAuthRouteState>(BasePath::Api(ApiBase::Oauth), RouteGroup::Oauth)
        .route(
            Method::POST,
            "/revoke",
            endpoints::revoke::handle_revoke,
            OAUTH_REVOKE,
        )
        .build()
}
