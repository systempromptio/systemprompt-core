//! The relay member's route shapes at `/api/v1/relay`.
//!
//! Each credentialed route is handler-verified, named for the credential its
//! handler checks: the desktop's person token, the phone's device credential
//! (`sprd1_` or `sprm1_`), the signed-in phone's mobile credential
//! (`sprm1_`), the phone's `relay-mobile` token and the one-time pairing
//! token. Only the phone's sign-in steps (discovery, the browser consent page
//! and its decision, the PKCE code exchange) are public, and only at the
//! routes `RELAY_AUTH_ROUTES` pins.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{Method, PrivilegedShape, RoutePin};
use systemprompt_extension::router::{Allowance, ApiBase, BasePath, BaseRef};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, RateBudget, RateLimit, RouteGroup,
};

use super::core_id::CoreId;
use super::parts::{limits, shape};

const RELAY_AUTH_ROUTES: &[RoutePin] = &[
    (Method::GET, "/mobile/discovery"),
    (Method::GET, "/mobile/authorize"),
    (Method::POST, "/mobile/authorize/decision"),
    (Method::POST, "/mobile/token"),
];

const RELAY_BASE: BaseRef = BaseRef::Path(BasePath::Api(ApiBase::Relay));
const RELAY_RATE: RateLimit = RateLimit::new("relay", RateBudget::PerSecond(50));
const RELAY_SIGN_IN_RATE: RateLimit = RateLimit::new("relay_sign_in", RateBudget::PerSecond(2));

const fn verified(verifier: HandlerVerifier) -> PrivilegedShape {
    PrivilegedShape {
        owner: CoreId::RelayHttp.id(),
        base: RELAY_BASE,
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::HandlerVerified(verifier),
        shape: shape(
            AuthzPolicy::handler_verified(verifier),
            ContextKind::HandlerResolved,
            limits(RELAY_RATE),
        ),
        routes: None,
    }
}

pub(super) const SHAPES: &[PrivilegedShape] = &[
    PrivilegedShape {
        owner: CoreId::RelayHttp.id(),
        base: RELAY_BASE,
        group: RouteGroup::ContentAndMisc,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RELAY_SIGN_IN_RATE),
        ),
        routes: Some(RELAY_AUTH_ROUTES),
    },
    verified(HandlerVerifier::RelayPersonToken),
    verified(HandlerVerifier::RelayDeviceCredential),
    verified(HandlerVerifier::RelayMobileCredential),
    verified(HandlerVerifier::RelayMobileToken),
    verified(HandlerVerifier::RelayPairingToken),
];
