//! Which member holds a base, or every route of a set.
//!
//! A member holds a base ([`holds_base`]) when the most specific reserved row
//! reaching the base path by its own reach — the path itself, a `Prefix` row
//! by text on its last segment or a `Subtree` row by segment — is the
//! member's: `/api/v1/consumer` holds `/api/v1/consumer-devices`, as it does
//! for routing. A member holds a set's routes
//! ([`holds_routes`]) when it holds the set's base, or holds each route's
//! full path the same way: a set at the web root whose every route lies in the
//! member's own rows is held although the root is not. A member holds a
//! provided-value condition ([`unheld_condition`] finds one it does not) when
//! the conferral row the composition binds it to names the member as holder.
//! A member holds a shared rate scope ([`foreign_rate_scope`] finds one it
//! does not) as the scope's anchor ([`shared_scope_anchor`]) names: it holds
//! the anchor base, or the set's base is one of the anchor's listed bases and
//! the member holds it, or the set declares at the own-prefixes gateway claim
//! and the built-in gateway prefix covering each def drawing the scope is one
//! of the anchor's listed prefixes and the member's. An anchor of a path kind
//! admits only a set at a path base, and a gateway anchor only a set at the
//! own-prefixes claim.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::base_ref::{BaseRef, GatewayPath};
use super::decl::{ProvidedValue, RouteCondition};
use super::overlap::{full_path, path_covers, row_contains};
use super::shape::{ApiBase, BasePath, RouteDef};

use crate::rate_scope::SharedRateScope;
use crate::reserved::{GatewayPrefix, Reservations, ReservedReach};

#[must_use]
pub fn holds_base(reservations: Reservations, base: &str, owner: &str) -> bool {
    reservations
        .paths()
        .filter(|entry| {
            entry.path == base || (entry.reach != ReservedReach::Exact && row_contains(entry, base))
        })
        .max_by_key(|entry| entry.path.len())
        .is_some_and(|entry| entry.owner == owner)
}

#[must_use]
pub fn holds_routes(
    reservations: Reservations,
    base: BaseRef,
    defs: &[RouteDef],
    owner: &str,
) -> bool {
    holds_base(reservations, base.path(), owner)
        || (!defs.is_empty()
            && defs
                .iter()
                .all(|def| holds_base(reservations, &full_path(base, def.path.as_str()), owner)))
}

#[must_use]
pub fn unheld_condition(
    reservations: Reservations,
    conditions: &[RouteCondition],
    owner: &str,
) -> Option<ProvidedValue> {
    conditions.iter().find_map(|condition| match *condition {
        RouteCondition::Provided(value)
            if reservations
                .provided_row(value)
                .is_none_or(|row| row.holder != owner) =>
        {
            Some(value)
        },
        RouteCondition::Provided(_)
        | RouteCondition::DocumentsEnabled
        | RouteCondition::McpProxyBackends
        | RouteCondition::Feature(_)
        | RouteCondition::GatewayOperations => None,
    })
}

/// Who may draw on a [`SharedRateScope`].
///
/// The holder of a base, the holder of one of the listed bases at that base,
/// or the holder of one of the listed built-in gateway prefixes for a def
/// that prefix covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeAnchor {
    Base(BasePath),
    Bases(&'static [ApiBase]),
    GatewayPrefixes(&'static [&'static str]),
}

const ADMIN_BASES: &[ApiBase] = &[
    ApiBase::AdminApiKeys,
    ApiBase::AdminCli,
    ApiBase::AdminServices,
];

const BRIDGE_AUTH_PREFIXES: &[&str] = &[
    "/auth/bridge/pat",
    "/auth/bridge/session",
    "/auth/bridge/session-pat",
    "/auth/bridge/oauth-client",
    "/auth/bridge/capabilities",
];

const BRIDGE_RELEASE_PREFIXES: &[&str] = &[
    "/bridge/latest",
    "/bridge/download",
    "/harness/latest",
    "/harness/download",
];

const GATEWAY_TRAFFIC_PREFIXES: &[&str] = &[
    "/",
    "/models",
    "/messages",
    "/responses",
    "/chat/completions",
    "/me/provider-credentials",
    "/otel",
    "/bridge/pubkey",
    "/bridge/profile",
    "/bridge/whoami",
    "/bridge/manifest",
    "/bridge/plugins",
    "/bridge/device",
    "/bridge/heartbeat",
    "/bridge/stream",
    "/bridge/drive/manifest",
    "/bridge/drive/changes",
    "/bridge/drive/blob",
    "/bridge/drive/commit",
    "/bridge/drive/presence",
    "/bridge/drive/proposals",
    "/bridge/drive/trash",
    "/bridge/drive/move",
    "/bridge/drive/token",
];

#[must_use]
pub const fn shared_scope_anchor(scope: SharedRateScope) -> ScopeAnchor {
    match scope {
        SharedRateScope::Documents => ScopeAnchor::Base(BasePath::Api(ApiBase::Documents)),
        SharedRateScope::ConsumerEvidence => ScopeAnchor::Base(BasePath::Api(ApiBase::Consumer)),
        SharedRateScope::Admin => ScopeAnchor::Bases(ADMIN_BASES),
        SharedRateScope::GatewayTraffic => ScopeAnchor::GatewayPrefixes(GATEWAY_TRAFFIC_PREFIXES),
        SharedRateScope::BridgeAuth => ScopeAnchor::GatewayPrefixes(BRIDGE_AUTH_PREFIXES),
        SharedRateScope::BridgeRelease => ScopeAnchor::GatewayPrefixes(BRIDGE_RELEASE_PREFIXES),
    }
}

fn covering_prefix(reservations: Reservations, path: &str) -> Option<GatewayPrefix> {
    reservations
        .gateway_prefixes()
        .filter(|row| path_covers(row.prefix, path))
        .max_by_key(|row| row.prefix.len())
        .copied()
}

fn holds_scope(
    reservations: Reservations,
    scope: SharedRateScope,
    base: BaseRef,
    def: &RouteDef,
    owner: &str,
) -> bool {
    match (shared_scope_anchor(scope), base) {
        (ScopeAnchor::Base(anchor), BaseRef::Path(_)) => {
            holds_base(reservations, anchor.path(), owner)
        },
        (ScopeAnchor::Bases(bases), BaseRef::Path(at)) => {
            bases.iter().any(|listed| BasePath::Api(*listed) == at)
                && holds_base(reservations, at.path(), owner)
        },
        (ScopeAnchor::GatewayPrefixes(prefixes), BaseRef::Gateway(GatewayPath::OwnPrefixes)) => {
            covering_prefix(reservations, def.path.as_str())
                .is_some_and(|row| row.owner == owner && prefixes.contains(&row.prefix))
        },
        (ScopeAnchor::Base(_) | ScopeAnchor::Bases(_), BaseRef::Gateway(_))
        | (ScopeAnchor::GatewayPrefixes(_), BaseRef::Path(_) | BaseRef::Gateway(_)) => false,
    }
}

#[must_use]
pub fn foreign_rate_scope(
    reservations: Reservations,
    base: BaseRef,
    defs: &[RouteDef],
    owner: &str,
) -> Option<SharedRateScope> {
    defs.iter()
        .filter_map(|def| def.spec.limits.rate.shared_scope.map(|scope| (scope, def)))
        .find(|(scope, def)| !holds_scope(reservations, *scope, base, def, owner))
        .map(|(scope, _)| scope)
}
