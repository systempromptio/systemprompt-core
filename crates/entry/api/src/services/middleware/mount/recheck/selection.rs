//! The re-check of what a route set selects beyond its per-route specs: only a
//! core member selects a protection layer, token gate, response contract,
//! named body limit or the unthrottled rate; a layer, gate or contract only at
//! a base whose reservation row it holds; and a token gate only over routes
//! whose handler-verified policy names the gate's verifier.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_extension::StandingTag;
use systemprompt_extension::admitted::AdmittedRouteSet;
use systemprompt_extension::reserved::Reservations;
use systemprompt_extension::router::{BasePath, BodyLimit};

use crate::services::middleware::MountError;

pub(super) fn recheck_selection(
    table: Reservations,
    admitted: &AdmittedRouteSet,
    base: BasePath,
) -> Result<(), MountError> {
    let set = &admitted.set;
    let core_only = set.selects_anything()
        || set.defs().iter().any(|def| {
            def.spec.limits.rate.is_unthrottled()
                || matches!(def.spec.limits.body, BodyLimit::Named(_))
        });
    if !core_only {
        return Ok(());
    }
    let owner = || admitted.owner.clone();
    if admitted.standing != StandingTag::Core {
        return Err(MountError::SelectionByInstall {
            base,
            owner: owner(),
        });
    }
    let holds_base = table
        .paths()
        .any(|row| row.path == base.path() && row.owner == admitted.owner.as_str());
    if set.selects_anything() && !holds_base {
        return Err(MountError::SelectionOnUnownedBase {
            base,
            owner: owner(),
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
