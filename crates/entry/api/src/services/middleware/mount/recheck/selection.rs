//! The re-check of what a route set selects beyond its per-route specs.
//!
//! Only a core member selects a protection layer, token gate, response
//! contract, named body limit, the unthrottled rate, an every-method route or
//! a trailing-slash path; any of them only at a base it holds, or over routes
//! that each lie in a row it holds (`holds_routes`: the most specific reserved
//! row covering the base, or each route's full path, is its own); an
//! every-method route only where its own non-exact row holds the literal head
//! of its path and no other owner's row lies below it
//! (`holds_parameter_subtrees`); a token gate only over routes whose
//! handler-verified policy names the gate's verifier; and a provided-value
//! condition only when the conferral row the table binds it to names the set's
//! owner as holder; a shared rate scope only when the set's owner holds it as
//! the scope's anchor names.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::StandingTag;
use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::reserved::Reservations;
use systemprompt_extension::router::{
    BasePath, foreign_rate_scope, holds_parameter_subtrees, holds_routes, unheld_condition,
};

use crate::services::middleware::MountError;

pub(super) fn recheck_selection(
    table: Reservations,
    admitted: &AdmittedRouteSet,
    base: BasePath,
) -> Result<(), MountError> {
    let set = &admitted.set;
    if !set.selects_core_only() {
        return Ok(());
    }
    let owner = || admitted.owner.clone();
    if admitted.standing != StandingTag::Core {
        return Err(MountError::SelectionByInstall {
            base,
            owner: owner(),
        });
    }
    if !holds_routes(table, set.base(), set.defs(), admitted.owner.as_str())
        || !holds_parameter_subtrees(table, set.base(), set.defs(), admitted.owner.as_str())
    {
        return Err(MountError::SelectionOnUnownedBase {
            base,
            owner: owner(),
        });
    }
    if let Some(value) = unheld_condition(table, set.conditions(), admitted.owner.as_str()) {
        return Err(MountError::ConditionRowUnheld {
            base,
            owner: owner(),
            value,
        });
    }
    if let Some(scope) = foreign_rate_scope(table, set.base(), set.defs(), admitted.owner.as_str())
    {
        return Err(MountError::SharedRateScopeForeign {
            base,
            owner: owner(),
            scope,
        });
    }
    if let Some(gate) = set.token_gate()
        && set
            .defs()
            .iter()
            .any(|def| def.spec.policy.handler_verifier() != Some(gate.verifier))
    {
        return Err(MountError::TokenGateMismatch {
            base,
            owner: owner(),
        });
    }
    Ok(())
}
