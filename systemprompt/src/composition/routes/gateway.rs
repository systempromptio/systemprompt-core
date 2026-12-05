//! Gateway-route admission against the gateway conferrals.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::ContributionError;
use systemprompt_extension::admitted::AdmittedGatewayRoute;
use systemprompt_extension::router::{
    Allowance, BaseRef, GatewayDefRefusal, first_overlap, path_covers, refused_gateway_def,
};

use super::contribution;
use crate::composition::DeclaredMember;
use crate::composition::error::CompositionError;

pub(super) fn admit_gateway_route(
    member: &DeclaredMember,
    decl: systemprompt_extension::router::GatewayRouteDecl,
) -> Result<AdmittedGatewayRoute, CompositionError> {
    let Some(path) = decl.path() else {
        let kind = ContributionError::RouteSetKind(decl.router.base());
        return Err(contribution(member, kind));
    };
    let base = BaseRef::Gateway(path);
    let Some(conferral) = member.standing.terms().and_then(|terms| {
        terms
            .conferrals()
            .find(|c| c.base == base && c.allowance == Allowance::GatewayRoute)
    }) else {
        return Err(CompositionError::UnlistedGatewayRoute {
            owner: member.id.clone(),
        });
    };
    let relative = systemprompt_models::modules::ApiPaths::gateway_relative(path.path());
    if let Some(builtin) = systemprompt_extension::reserved::BUILTIN_GATEWAY_PREFIXES
        .iter()
        .copied()
        .find(|prefix| path_covers(relative, prefix))
    {
        return Err(CompositionError::GatewayRouteShadowsBuiltin {
            owner: member.id.clone(),
            builtin,
        });
    }
    for def in decl.router.defs() {
        match refused_gateway_def(path, def) {
            Some(GatewayDefRefusal::UnderBuiltin { path, builtin }) => {
                return Err(CompositionError::GatewayRouteUnderBuiltin {
                    owner: member.id.clone(),
                    path,
                    builtin,
                });
            },
            Some(GatewayDefRefusal::OutsideClaim { path, claimed }) => {
                return Err(CompositionError::GatewayRouteOutsideClaim {
                    owner: member.id.clone(),
                    path,
                    claimed,
                });
            },
            None => {},
        }
    }
    let shape_ok = decl.limits == conferral.shape.limits
        && decl.router.group() == conferral.group
        && decl
            .router
            .defs()
            .iter()
            .all(|def| def.spec.shape() == conferral.shape);
    if !shape_ok {
        return Err(CompositionError::ConferralShapeMismatch {
            owner: member.id.clone(),
            base,
        });
    }
    Ok(AdmittedGatewayRoute {
        owner: member.id.clone(),
        decl,
    })
}

pub(super) fn check_gateway_overlaps(
    routes: &[AdmittedGatewayRoute],
) -> Result<(), CompositionError> {
    for (index, first) in routes.iter().enumerate() {
        if let Some(second) = routes[index + 1..]
            .iter()
            .find(|other| other.decl.router.base() == first.decl.router.base())
        {
            return Err(CompositionError::GatewayRouteOverlap {
                first: first.owner.clone(),
                second: second.owner.clone(),
            });
        }
    }
    let defs = routes.iter().flat_map(|route| {
        let set = &route.decl.router;
        set.defs().iter().map(|def| (set.base(), def))
    });
    match first_overlap(defs) {
        Some(overlap) => Err(CompositionError::RouteConflict {
            method: overlap.method,
            path: overlap.path,
        }),
        None => Ok(()),
    }
}
