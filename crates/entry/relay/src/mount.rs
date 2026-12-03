//! The relay route set at [`RELAY_BASE`], and the same routes as a plain
//! router for tests.
//!
//! Every route is public at the host gate: each handler authenticates its
//! caller itself (a person token, a device credential, a pairing token, a
//! browser session cookie or a one-time code) and denies by default.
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
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};

use crate::paths::{
    DESKTOP_SOCKET, DEVICE, DEVICE_SOCKET, DEVICES, MOBILE_AUTHORIZE, MOBILE_DECISION,
    MOBILE_DISCOVERY, MOBILE_REFRESH, MOBILE_REVOKE, MOBILE_SESSION, MOBILE_TOKEN, PAIRING_CLAIM,
    PAIRINGS, RELAY_BASE,
};
use crate::state::RelayHttpState;
use crate::{http, mobile, ws};

pub const RELAY_BASE_PATH: BasePath = BasePath::Api(ApiBase::Extension(RELAY_BASE));

const SELF_VERIFIED: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("relay", RateBudget::PerSecond(50)),
        body: BodyLimit::Default,
    },
);

impl FromState for RelayHttpState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        r.get::<Self>()
    }
}

#[must_use]
pub fn relay_routes() -> RouteSet {
    RouteSet::at::<RelayHttpState>(RELAY_BASE_PATH, RouteGroup::ContentAndMisc)
        .route(
            Method::GET,
            DESKTOP_SOCKET,
            ws::desktop_socket,
            SELF_VERIFIED,
        )
        .route(Method::GET, DEVICE_SOCKET, ws::device_socket, SELF_VERIFIED)
        .route(
            Method::POST,
            PAIRINGS,
            http::pairings::create,
            SELF_VERIFIED,
        )
        .route(
            Method::POST,
            PAIRING_CLAIM,
            http::pairings::claim,
            SELF_VERIFIED,
        )
        .route(Method::GET, DEVICES, http::devices::list, SELF_VERIFIED)
        .route(Method::DELETE, DEVICE, http::devices::revoke, SELF_VERIFIED)
        .route(
            Method::GET,
            MOBILE_DISCOVERY,
            mobile::token::discovery,
            SELF_VERIFIED,
        )
        .route(
            Method::GET,
            MOBILE_AUTHORIZE,
            mobile::authorize::show,
            SELF_VERIFIED,
        )
        .route(
            Method::POST,
            MOBILE_DECISION,
            mobile::authorize::decide,
            SELF_VERIFIED,
        )
        .route(
            Method::POST,
            MOBILE_TOKEN,
            mobile::token::exchange,
            SELF_VERIFIED,
        )
        .route(
            Method::POST,
            MOBILE_REFRESH,
            mobile::session::refresh,
            SELF_VERIFIED,
        )
        .route(
            Method::GET,
            MOBILE_SESSION,
            mobile::session::current,
            SELF_VERIFIED,
        )
        .route(
            Method::POST,
            MOBILE_REVOKE,
            mobile::session::revoke,
            SELF_VERIFIED,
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
