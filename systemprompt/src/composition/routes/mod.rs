//! Route-set and gateway-route admission against the conferrals.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

#![cfg(feature = "api")]

use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::router::{
    Allowance, ApiBase, BasePath, BaseRef, RouteDef, RouteSet, WebBase, first_overlap,
    foreign_rate_scope, holds_parameter_subtrees, holds_routes, refused_reservation,
    reserved_below, unheld_condition,
};
use systemprompt_extension::{ContextKind, ContributionError, StandingTag};

mod gateway;

pub(super) use self::gateway::{admit_gateway_route, check_gateway_overlaps};
use super::error::CompositionError;
use super::reference::reservations;
use super::{Conferral, DeclaredMember};

pub(super) fn admit_route_set(
    member: &DeclaredMember,
    set: RouteSet,
) -> Result<AdmittedRouteSet, CompositionError> {
    let base = set.base();
    let BaseRef::Path(path) = base else {
        return Err(contribution(member, ContributionError::RouteSetKind(base)));
    };
    if let BasePath::Api(ApiBase::Extension(prefix)) = path
        && reserved_below(reservations(), prefix).is_some()
    {
        return Err(contribution(member, ContributionError::InvalidBase(prefix)));
    }
    admit_selection(member, path, &set)?;
    let conferrals: Vec<&'static Conferral> = member
        .standing
        .terms()
        .map(|terms| terms.conferrals().filter(|c| c.base == base).collect())
        .unwrap_or_default();
    admit_services(member, path, &set, conferrals.is_empty())?;
    if conferrals.is_empty() {
        admit_unconferred(member, path, &set)?;
        admit_reserved(member, &set)?;
        return Ok(AdmittedRouteSet {
            owner: member.id.clone(),
            standing: member.standing.tag(),
            set,
            handles: Vec::new(),
        });
    }
    let counting: Vec<&Conferral> = conferrals
        .iter()
        .copied()
        .filter(|c| !matches!(c.allowance, Allowance::KernelHandle(_)))
        .collect();
    check_def_shapes(member, base, &set, &counting)?;
    let mut handles = Vec::new();
    for conferral in &conferrals {
        if let Allowance::KernelHandle(handle) = conferral.allowance {
            let backed = counting
                .iter()
                .any(|c| c.group == conferral.group && c.shape == conferral.shape);
            if !backed {
                return Err(CompositionError::ConferralShapeMismatch {
                    owner: member.id.clone(),
                    base,
                });
            }
            handles.push(handle);
        }
    }
    admit_reserved(member, &set)?;
    Ok(AdmittedRouteSet {
        owner: member.id.clone(),
        standing: member.standing.tag(),
        set,
        handles,
    })
}

fn check_def_shapes(
    member: &DeclaredMember,
    base: BaseRef,
    set: &RouteSet,
    counting: &[&Conferral],
) -> Result<(), CompositionError> {
    for def in set.defs() {
        let pinned = counting.iter().any(|c| {
            c.routes.is_some_and(|routes| {
                routes
                    .iter()
                    .any(|(m, p)| *m == def.method && *p == def.path.as_str())
            })
        });
        let matches = counting
            .iter()
            .filter(|c| {
                c.group == set.group()
                    && c.shape == def.spec.shape()
                    && c.routes.map_or(!pinned, |routes| {
                        routes
                            .iter()
                            .any(|(m, p)| *m == def.method && *p == def.path.as_str())
                    })
            })
            .count();
        if matches != 1 {
            return Err(CompositionError::ConferralShapeMismatch {
                owner: member.id.clone(),
                base,
            });
        }
    }
    Ok(())
}

fn admit_selection(
    member: &DeclaredMember,
    base: BasePath,
    set: &RouteSet,
) -> Result<(), CompositionError> {
    if !set.selects_core_only() {
        return Ok(());
    }
    let owner = || member.id.clone();
    if member.standing.tag() != StandingTag::Core {
        return Err(CompositionError::SelectionByInstall {
            owner: owner(),
            base,
        });
    }
    if !holds_routes(reservations(), set.base(), set.defs(), member.id.as_str())
        || !holds_parameter_subtrees(reservations(), set.base(), set.defs(), member.id.as_str())
    {
        return Err(CompositionError::SelectionOnUnownedBase {
            owner: owner(),
            base,
        });
    }
    if let Some(value) = unheld_condition(reservations(), set.conditions(), member.id.as_str()) {
        return Err(CompositionError::ConditionRowUnheld {
            owner: owner(),
            base,
            value,
        });
    }
    if let Some(scope) =
        foreign_rate_scope(reservations(), set.base(), set.defs(), member.id.as_str())
    {
        return Err(CompositionError::SharedRateScopeForeign {
            owner: owner(),
            base,
            scope,
        });
    }
    if let Some(gate) = set.token_gate()
        && set
            .defs()
            .iter()
            .any(|def| def.spec.policy.handler_verifier() != Some(gate.verifier))
    {
        return Err(CompositionError::TokenGateMismatch {
            owner: owner(),
            base,
        });
    }
    let ui_gate = set
        .token_gate()
        .is_some_and(|gate| gate.context == ContextKind::UserUi);
    let ui_conferred = member.standing.terms().is_some_and(|terms| {
        terms
            .conferrals()
            .any(|c| c.base == BaseRef::Path(base) && c.allowance == Allowance::UiSession)
    });
    if ui_gate && !ui_conferred {
        return Err(CompositionError::NotConferred {
            owner: owner(),
            base,
            allowance: Allowance::UiSession,
        });
    }
    Ok(())
}

fn admit_services(
    member: &DeclaredMember,
    base: BasePath,
    set: &RouteSet,
    unconferred: bool,
) -> Result<(), CompositionError> {
    if !set.defs().iter().any(RouteDef::is_service) {
        return Ok(());
    }
    let open_base = matches!(
        base,
        BasePath::Api(ApiBase::Extension(_)) | BasePath::Web(WebBase::Root)
    );
    if member.standing.tag() != StandingTag::Install || !unconferred || !open_base {
        return Err(CompositionError::ServiceNotAdmitted {
            owner: member.id.clone(),
            base,
        });
    }
    Ok(())
}

fn admit_reserved(member: &DeclaredMember, set: &RouteSet) -> Result<(), CompositionError> {
    let holder = (member.standing.tag() == StandingTag::Core).then_some(member.id.as_str());
    for def in set.defs() {
        if let Some(reserved) = refused_reservation(reservations(), set.base(), def, holder) {
            return Err(CompositionError::ReservedPrefix {
                owner: member.id.clone(),
                prefix: reserved.path,
            });
        }
    }
    Ok(())
}

fn contribution(member: &DeclaredMember, source: ContributionError) -> CompositionError {
    CompositionError::Contribution {
        owner: member.id.clone(),
        source,
    }
}

fn admit_unconferred(
    member: &DeclaredMember,
    base: BasePath,
    set: &RouteSet,
) -> Result<(), CompositionError> {
    use systemprompt_extension::HandlerVerifier;
    use systemprompt_extension::router::BodyLimit;

    let refuse = |allowance: Allowance| CompositionError::NotConferred {
        owner: member.id.clone(),
        base,
        allowance,
    };
    if base == BasePath::Web(WebBase::TrackEngagement) {
        return Err(refuse(Allowance::WebPath));
    }
    if let Some(prefix) = base.reserved_prefix(reservations()) {
        return Err(CompositionError::ReservedPrefix {
            owner: member.id.clone(),
            prefix,
        });
    }
    match base {
        BasePath::Api(ApiBase::Extension(_)) | BasePath::Web(_) => {},
        BasePath::Api(_) => return Err(refuse(Allowance::Plain)),
    }
    for def in set.defs() {
        if let Some(verifier) = def.spec.policy.handler_verifier() {
            return Err(refuse(Allowance::HandlerVerified(verifier)));
        }
        if def.spec.context == ContextKind::HandlerResolved {
            return Err(refuse(Allowance::HandlerVerified(
                HandlerVerifier::GatewayCredential,
            )));
        }
        if def.spec.context == ContextKind::UserUi {
            return Err(refuse(Allowance::UiSession));
        }
        if def.spec.limits.body == BodyLimit::Agent {
            return Err(refuse(Allowance::BodyLimit));
        }
    }
    Ok(())
}

pub(super) fn check_route_conflicts(routes: &[AdmittedRouteSet]) -> Result<(), CompositionError> {
    let defs = routes.iter().flat_map(|admitted| {
        admitted
            .set
            .defs()
            .iter()
            .map(|def| (admitted.set.base(), def))
    });
    match first_overlap(defs) {
        Some(overlap) => Err(CompositionError::RouteConflict {
            method: overlap.method,
            path: overlap.path,
        }),
        None => Ok(()),
    }
}
