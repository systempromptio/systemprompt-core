//! Which member holds a base, or every route of a set.
//!
//! A member holds a base ([`holds_base`]) when the most specific reserved row
//! covering the base path segment by segment — the path itself, or a
//! `Prefix` or `Subtree` row whose segments lead it — is the member's. Text
//! reach does not count: `/api/v1/consumer` does not cover
//! `/api/v1/consumer-devices` for this check. A member holds a set's routes
//! ([`holds_routes`]) when it holds the set's base, or holds each route's
//! full path the same way: a set at the web root whose every route lies in the
//! member's own rows is held although the root is not.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::base_ref::BaseRef;
use super::overlap::{full_path, path_covers};
use super::shape::RouteDef;

use crate::reserved::{Reservations, ReservedReach};

#[must_use]
pub fn holds_base(reservations: Reservations, base: &str, owner: &str) -> bool {
    reservations
        .paths()
        .filter(|entry| {
            entry.path == base
                || (entry.reach != ReservedReach::Exact && path_covers(entry.path, base))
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
