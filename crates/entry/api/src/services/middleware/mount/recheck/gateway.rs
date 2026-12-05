//! The re-check of an admitted gateway route against the gateway shapes of the
//! reservation table and the built-in gateway prefixes.
//!
//! Each def's shape is a gateway-route shape its owner holds at the claim, a
//! def at the own-prefixes claim lies under a built-in prefix its owner holds,
//! and a gateway route selects no protection layer, token gate, response
//! contract or step-up and waits on no provided value, and declares a named
//! body limit or the unthrottled rate only when its owner is core. A
//! declaration at the own-prefixes claim is refused outright, after its defs
//! are checked against the built-in prefixes: the gateway has no word yet that
//! confines and verifies such a route.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_extension::StandingTag;
use systemprompt_extension::admitted::AdmittedGatewayRoute;
use systemprompt_extension::reserved::{BUILTIN_GATEWAY_PREFIXES, Reservations};
use systemprompt_extension::router::{
    Allowance, BaseRef, GatewayDefRefusal, GatewayPath, RouteDef, path_covers, refused_gateway_def,
    refused_own_prefix_def,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::modules::ApiPaths;

use super::check_owner;
use crate::services::middleware::MountError;

pub(super) fn recheck_gateway_route(
    table: Reservations,
    route: &AdmittedGatewayRoute,
    standing: StandingTag,
    holders: &mut HashMap<ExtensionId, &'static str>,
) -> Result<(), MountError> {
    let Some(path) = route.decl.path() else {
        return Err(MountError::RouteSetKind(route.decl.router.base()));
    };
    let base = BaseRef::Gateway(path);
    if route.decl.router.selects_anything()
        || route.decl.router.waits_on_provided()
        || route.decl.router.shares_rate_scope()
        || (route.decl.router.selects_core_only() && standing != StandingTag::Core)
    {
        return Err(MountError::GatewayRouteSelection {
            owner: route.owner.clone(),
        });
    }
    if path != GatewayPath::OwnPrefixes {
        let relative = ApiPaths::gateway_relative(path.path());
        if let Some(builtin) = BUILTIN_GATEWAY_PREFIXES
            .iter()
            .copied()
            .find(|prefix| path_covers(relative, prefix))
        {
            return Err(MountError::GatewayShadowsBuiltin(builtin));
        }
    }
    for def in route.decl.router.defs() {
        let refusal = if path == GatewayPath::OwnPrefixes {
            refused_own_prefix_def(table, route.owner.as_str(), def)
        } else {
            refused_gateway_def(path, def)
        };
        match refusal {
            Some(GatewayDefRefusal::UnderBuiltin { path, builtin }) => {
                return Err(MountError::GatewayRouteUnderBuiltin { path, builtin });
            },
            Some(GatewayDefRefusal::OutsideClaim { path, claimed }) => {
                return Err(MountError::GatewayRouteOutsideClaim { path, claimed });
            },
            None => {},
        }
    }
    if path == GatewayPath::OwnPrefixes {
        return Err(MountError::OwnPrefixesRefused {
            owner: route.owner.clone(),
        });
    }
    for def in route.decl.router.defs() {
        let entry = listed_shape(table, route, base, def, true)
            .or_else(|| listed_shape(table, route, base, def, false))
            .ok_or(MountError::UnlistedPrivilege {
                base,
                allowance: Allowance::GatewayRoute,
            })?;
        check_owner(base, &route.owner, entry, holders)?;
    }
    Ok(())
}

fn listed_shape(
    table: Reservations,
    route: &AdmittedGatewayRoute,
    base: BaseRef,
    def: &RouteDef,
    own: bool,
) -> Option<&'static str> {
    table
        .shapes()
        .find(|entry| {
            entry.base == base
                && entry.allowance == Allowance::GatewayRoute
                && entry.group == route.decl.router.group()
                && entry.shape == def.spec.shape()
                && (!own || entry.owner == route.owner.as_str())
        })
        .map(|entry| entry.owner)
}
