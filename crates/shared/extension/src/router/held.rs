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
//! does not) when it holds the scope's anchor base ([`shared_scope_base`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::base_ref::BaseRef;
use super::decl::{ProvidedValue, RouteCondition};
use super::overlap::{full_path, row_contains};
use super::shape::{ApiBase, BasePath, RouteDef};

use crate::protection::SharedRateScope;
use crate::reserved::{Reservations, ReservedReach};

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
        | RouteCondition::Feature(_) => None,
    })
}

#[must_use]
pub const fn shared_scope_base(scope: SharedRateScope) -> BasePath {
    match scope {
        SharedRateScope::Documents => BasePath::Api(ApiBase::Documents),
        SharedRateScope::ConsumerEvidence => BasePath::Api(ApiBase::Consumer),
    }
}

#[must_use]
pub fn foreign_rate_scope(
    reservations: Reservations,
    defs: &[RouteDef],
    owner: &str,
) -> Option<SharedRateScope> {
    defs.iter()
        .filter_map(|def| def.spec.limits.rate.shared_scope)
        .find(|scope| !holds_base(reservations, shared_scope_base(*scope).path(), owner))
}
