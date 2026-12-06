//! Gateway-route admission against the gateway conferrals.
//!
//! Each def's shape matches one gateway-route conferral its member holds at
//! the claim, so one declaration may carry several rate limits. A declaration
//! at the own-prefixes claim lands only under built-in gateway prefixes its
//! member holds; any number of them may stand at that claim, and their defs
//! join the route-conflict check. A declaration selects no protection layer,
//! token gate, response contract, step-up or subject rate and waits on no
//! provided value, and only a core member's declares a named body limit or the
//! unthrottled rate. Only a core member's declaration at the own-prefixes
//! claim draws on a shared rate scope, one its member holds, or leaves the
//! gateway credential to its handlers, and only when every route's policy is
//! the gateway credential verified by the handler.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::admitted::AdmittedGatewayRoute;
use systemprompt_extension::reserved::BUILTIN_GATEWAY_PREFIXES;
use systemprompt_extension::router::{
    Allowance, BaseRef, GatewayDefRefusal, GatewayPath, GatewayRouteDecl, GatewayVerification,
    first_overlap, foreign_rate_scope, path_covers, refused_gateway_def, refused_own_prefix_def,
};
use systemprompt_extension::{ContributionError, StandingTag};
use systemprompt_models::modules::ApiPaths;

use super::contribution;
use crate::composition::error::CompositionError;
use crate::composition::reference::reservations;
use crate::composition::{Conferral, DeclaredMember};

pub(in crate::composition) fn admit_gateway_route(
    member: &DeclaredMember,
    decl: GatewayRouteDecl,
) -> Result<AdmittedGatewayRoute, CompositionError> {
    let Some(path) = decl.path() else {
        let kind = ContributionError::RouteSetKind(decl.router.base());
        return Err(contribution(member, kind));
    };
    let base = BaseRef::Gateway(path);
    let owner = || member.id.clone();
    let core = member.standing.tag() == StandingTag::Core;
    let own_core = path == GatewayPath::OwnPrefixes && core;
    if decl.router.selects_anything()
        || decl.router.waits_on_provided()
        || (decl.router.shares_rate_scope() && !own_core)
        || (decl.router.selects_core_only() && !core)
        || (decl.verification() == GatewayVerification::Handler && !own_core)
        || decl.handler_verification_unbacked()
        || foreign_rate_scope(reservations(), base, decl.router.defs(), member.id.as_str())
            .is_some()
    {
        return Err(CompositionError::GatewayRouteSelection { owner: owner() });
    }
    let conferrals: Vec<&Conferral> = member
        .standing
        .terms()
        .map(|terms| {
            terms
                .conferrals()
                .filter(|c| c.base == base && c.allowance == Allowance::GatewayRoute)
                .collect()
        })
        .unwrap_or_default();
    if conferrals.is_empty() {
        return Err(CompositionError::UnlistedGatewayRoute { owner: owner() });
    }
    if path != GatewayPath::OwnPrefixes {
        let relative = ApiPaths::gateway_relative(path.path());
        if let Some(builtin) = BUILTIN_GATEWAY_PREFIXES
            .iter()
            .copied()
            .find(|prefix| path_covers(relative, prefix))
        {
            return Err(CompositionError::GatewayRouteShadowsBuiltin {
                owner: owner(),
                builtin,
            });
        }
    }
    refuse_defs(member, path, &decl)?;
    let shape_ok = decl.router.defs().iter().all(|def| {
        conferrals
            .iter()
            .any(|c| c.group == decl.router.group() && c.shape == def.spec.shape())
    });
    if !shape_ok {
        return Err(CompositionError::ConferralShapeMismatch {
            owner: owner(),
            base,
        });
    }
    Ok(AdmittedGatewayRoute {
        owner: member.id.clone(),
        decl,
    })
}

fn refuse_defs(
    member: &DeclaredMember,
    path: GatewayPath,
    decl: &GatewayRouteDecl,
) -> Result<(), CompositionError> {
    let owner = || member.id.clone();
    for def in decl.router.defs() {
        let refusal = if path == GatewayPath::OwnPrefixes {
            refused_own_prefix_def(reservations(), member.id.as_str(), def)
        } else {
            refused_gateway_def(path, def)
        };
        match refusal {
            Some(GatewayDefRefusal::UnderBuiltin { path, builtin }) => {
                return Err(CompositionError::GatewayRouteUnderBuiltin {
                    owner: owner(),
                    path,
                    builtin,
                });
            },
            Some(GatewayDefRefusal::OutsideClaim { path, claimed }) => {
                return Err(CompositionError::GatewayRouteOutsideClaim {
                    owner: owner(),
                    path,
                    claimed,
                });
            },
            None => {},
        }
    }
    Ok(())
}

pub(in crate::composition) fn check_gateway_overlaps(
    routes: &[AdmittedGatewayRoute],
) -> Result<(), CompositionError> {
    for (index, first) in routes.iter().enumerate() {
        if let Some(second) = routes[index + 1..].iter().find(|other| {
            other.decl.router.base() == first.decl.router.base()
                && other.decl.path() != Some(GatewayPath::OwnPrefixes)
        }) {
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
