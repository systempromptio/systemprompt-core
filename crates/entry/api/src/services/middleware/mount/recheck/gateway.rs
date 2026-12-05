//! The re-check of an admitted gateway route against the gateway shapes of the
//! reservation table and the built-in gateway prefixes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use systemprompt_extension::admitted::AdmittedGatewayRoute;
use systemprompt_extension::reserved::{BUILTIN_GATEWAY_PREFIXES, Reservations};
use systemprompt_extension::router::{
    Allowance, BaseRef, GatewayDefRefusal, path_covers, refused_gateway_def,
};
use systemprompt_identifiers::ExtensionId;
use systemprompt_models::modules::ApiPaths;

use super::check_owner;
use crate::services::middleware::MountError;

pub(super) fn recheck_gateway_route(
    table: Reservations,
    route: &AdmittedGatewayRoute,
    holders: &mut HashMap<ExtensionId, &'static str>,
) -> Result<(), MountError> {
    let Some(path) = route.decl.path() else {
        return Err(MountError::RouteSetKind(route.decl.router.base()));
    };
    let base = BaseRef::Gateway(path);
    let relative = ApiPaths::gateway_relative(path.path());
    if let Some(builtin) = BUILTIN_GATEWAY_PREFIXES
        .iter()
        .copied()
        .find(|prefix| path_covers(relative, prefix))
    {
        return Err(MountError::GatewayShadowsBuiltin(builtin));
    }
    for def in route.decl.router.defs() {
        match refused_gateway_def(path, def) {
            Some(GatewayDefRefusal::UnderBuiltin { path, builtin }) => {
                return Err(MountError::GatewayRouteUnderBuiltin { path, builtin });
            },
            Some(GatewayDefRefusal::OutsideClaim { path, claimed }) => {
                return Err(MountError::GatewayRouteOutsideClaim { path, claimed });
            },
            None => {},
        }
    }
    let entry = table
        .shapes()
        .find(|entry| {
            entry.base == base
                && entry.allowance == Allowance::GatewayRoute
                && entry.group == route.decl.router.group()
                && entry.shape.limits == route.decl.limits
                && route
                    .decl
                    .router
                    .defs()
                    .iter()
                    .all(|def| def.spec.shape() == entry.shape)
        })
        .ok_or(MountError::UnlistedPrivilege {
            base,
            allowance: Allowance::GatewayRoute,
        })?;
    check_owner(base, &route.owner, entry.owner, holders)
}
