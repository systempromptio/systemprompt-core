//! The `gateway-http` member's route shapes.
//!
//! At the own-prefixes gateway claim: the inference, catalogue, bridge and
//! principal-bound routes under the shared gateway traffic rate scope, and the
//! bridge and harness release routes under the shared bridge release scope,
//! each with the bearer window and the gateway credential. At
//! `/api/public/gateway`: the public API-key session mint under the public
//! OAuth rate scope. At the web root: the bridge discovery document, pinned
//! public under its own `wellknown_bridge` rate scope.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::reserved::{Method, PrivilegedShape, RoutePin};
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, GatewayPath, RouteShape, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, HandlerVerifier, RateBudget, RateLimit, RouteGroup, SharedRateScope,
};
use systemprompt_models::modules::ApiPaths;

use super::core_id::CoreId;
use super::parts::{limits, shape};

pub(crate) const BRIDGE_DISCOVERY_ROUTES: &[RoutePin] =
    &[(Method::GET, ApiPaths::WELLKNOWN_BRIDGE)];

const fn gateway_credential(scope: SharedRateScope) -> RouteShape {
    shape(
        AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential),
        ContextKind::HandlerResolved,
        limits(RateLimit::shared(scope).with_bearer_window()),
    )
}

const fn own_prefixes(scope: SharedRateScope) -> PrivilegedShape {
    PrivilegedShape {
        owner: CoreId::GatewayHttp.id(),
        base: BaseRef::Gateway(GatewayPath::OwnPrefixes),
        group: RouteGroup::Gateway,
        allowance: Allowance::GatewayRoute,
        shape: gateway_credential(scope),
        routes: None,
    }
}

pub(super) const SHAPES: &[PrivilegedShape] = &[
    own_prefixes(SharedRateScope::GatewayTraffic),
    own_prefixes(SharedRateScope::BridgeRelease),
    PrivilegedShape {
        owner: CoreId::GatewayHttp.id(),
        base: BaseRef::Path(BasePath::Api(ApiBase::GatewayPublic)),
        group: RouteGroup::Gateway,
        allowance: Allowance::ReservedPrefix,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::new("oauth_public", RateBudget::OauthPublic)),
        ),
        routes: None,
    },
    PrivilegedShape {
        owner: CoreId::GatewayHttp.id(),
        base: BaseRef::Path(BasePath::Web(WebBase::Root)),
        group: RouteGroup::WellKnown,
        allowance: Allowance::Plain,
        shape: shape(
            AuthzPolicy::public(),
            ContextKind::Public,
            limits(RateLimit::new("wellknown_bridge", RateBudget::PerSecond(5))),
        ),
        routes: Some(BRIDGE_DISCOVERY_ROUTES),
    },
];
