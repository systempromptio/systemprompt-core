//! The relay route set at [`RELAY_BASE`], and the same routes as a plain
//! router for tests.
//!
//! The host gate knows none of the relay's credentials, so each credentialed
//! route is handler-verified, naming the one credential its handler checks
//! before any effect: the desktop's person token (the desktop socket, pairing
//! creation, the devices list and revocation), the phone's device credential
//! (the device socket), the signed-in phone's mobile credential (refresh and
//! sign-out), the phone's `relay-mobile` token (the session read) and the
//! one-time pairing token (the claim). Only the phone's sign-in steps are
//! public: discovery, the consent page and its decision (each behind the
//! instance's browser sign-in and a one-time consent request token) and the
//! code exchange (a one-time code and its PKCE verifier).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Router;
use axum::http::Method;
use axum::routing::{delete, get, post};
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, HandlerVerifier, MissingDependency, RateBudget, RateLimit,
    Resolved, RouteGroup,
};

use crate::paths::{
    DESKTOP_SOCKET, DEVICE, DEVICE_SOCKET, DEVICES, MOBILE_AUTHORIZE, MOBILE_DECISION,
    MOBILE_DISCOVERY, MOBILE_REFRESH, MOBILE_REVOKE, MOBILE_SESSION, MOBILE_TOKEN, PAIRING_CLAIM,
    PAIRINGS, RELAY_BASE,
};
use crate::state::RelayHttpState;
use crate::{http, mobile, ws};

pub const RELAY_BASE_PATH: BasePath = BasePath::Api(ApiBase::Relay);

const RELAY_LIMITS: RouteLimits = RouteLimits {
    rate: RateLimit::new("relay", RateBudget::PerSecond(50)),
    body: BodyLimit::Default,
};

const fn verified(verifier: HandlerVerifier) -> RouteSpec {
    RouteSpec::new(
        AuthzPolicy::handler_verified(verifier),
        ContextKind::HandlerResolved,
        RELAY_LIMITS,
    )
}

const PERSON: RouteSpec = verified(HandlerVerifier::RelayPersonToken);
const DEVICE_CREDENTIAL: RouteSpec = verified(HandlerVerifier::RelayDeviceCredential);
const MOBILE_CREDENTIAL: RouteSpec = verified(HandlerVerifier::RelayMobileCredential);
const MOBILE_SESSION_TOKEN: RouteSpec = verified(HandlerVerifier::RelayMobileToken);
const PAIRING_TOKEN: RouteSpec = verified(HandlerVerifier::RelayPairingToken);
const SIGN_IN: RouteSpec = RouteSpec::new(AuthzPolicy::public(), ContextKind::Public, RELAY_LIMITS);

impl FromState for RelayHttpState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        r.get::<Self>()
    }
}

#[must_use]
pub fn relay_routes() -> RouteSet {
    RouteSet::at::<RelayHttpState>(RELAY_BASE_PATH, RouteGroup::ContentAndMisc)
        .route(Method::GET, DESKTOP_SOCKET, ws::desktop_socket, PERSON)
        .route(
            Method::GET,
            DEVICE_SOCKET,
            ws::device_socket,
            DEVICE_CREDENTIAL,
        )
        .route(Method::POST, PAIRINGS, http::pairings::create, PERSON)
        .route(
            Method::POST,
            PAIRING_CLAIM,
            http::pairings::claim,
            PAIRING_TOKEN,
        )
        .route(Method::GET, DEVICES, http::devices::list, PERSON)
        .route(Method::DELETE, DEVICE, http::devices::revoke, PERSON)
        .route(
            Method::GET,
            MOBILE_DISCOVERY,
            mobile::token::discovery,
            SIGN_IN,
        )
        .route(
            Method::GET,
            MOBILE_AUTHORIZE,
            mobile::authorize::show,
            SIGN_IN,
        )
        .route(
            Method::POST,
            MOBILE_DECISION,
            mobile::authorize::decide,
            SIGN_IN,
        )
        .route(Method::POST, MOBILE_TOKEN, mobile::token::exchange, SIGN_IN)
        .route(
            Method::POST,
            MOBILE_REFRESH,
            mobile::session::refresh,
            MOBILE_CREDENTIAL,
        )
        .route(
            Method::GET,
            MOBILE_SESSION,
            mobile::session::current,
            MOBILE_SESSION_TOKEN,
        )
        .route(
            Method::POST,
            MOBILE_REVOKE,
            mobile::session::revoke,
            MOBILE_CREDENTIAL,
        )
        .build()
}

pub fn relay_router(state: RelayHttpState) -> Router {
    let routes = Router::new()
        .route(DESKTOP_SOCKET, get(ws::desktop_socket))
        .route(DEVICE_SOCKET, get(ws::device_socket))
        .route(PAIRINGS, post(http::pairings::create))
        .route(PAIRING_CLAIM, post(http::pairings::claim))
        .route(DEVICES, get(http::devices::list))
        .route(DEVICE, delete(http::devices::revoke))
        .route(MOBILE_DISCOVERY, get(mobile::token::discovery))
        .route(MOBILE_AUTHORIZE, get(mobile::authorize::show))
        .route(MOBILE_DECISION, post(mobile::authorize::decide))
        .route(MOBILE_TOKEN, post(mobile::token::exchange))
        .route(MOBILE_REFRESH, post(mobile::session::refresh))
        .route(MOBILE_SESSION, get(mobile::session::current))
        .route(MOBILE_REVOKE, post(mobile::session::revoke))
        .with_state(state);
    Router::new().nest(RELAY_BASE, routes)
}
