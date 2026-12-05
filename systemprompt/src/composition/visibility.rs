//! The visibility-seam check: only a core member contributes to the
//! [`VisibilitySlot`], and no subject kind is declared by two entries.
//!
//! It reads each stored builder's declared kinds before any factory runs; the
//! slot build refuses the same contributions again with the same errors.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::TypeId;

use systemprompt_extension::{SlotError, VisibilitySlot};
use systemprompt_identifiers::ExtensionId;

use super::error::CompositionError;
use super::{DeclaredMember, Standing};

pub(super) fn check_visibility_seams(enabled: &[DeclaredMember]) -> Result<(), CompositionError> {
    let slot = TypeId::of::<VisibilitySlot>();
    let mut declared: Vec<(&'static str, &ExtensionId)> = Vec::new();
    for member in enabled {
        for record in member
            .sink
            .slots()
            .iter()
            .filter(|record| record.slot() == slot)
        {
            if matches!(member.standing, Standing::Install) {
                return Err(SlotError::InstallVisibility {
                    owner: member.id.clone(),
                }
                .into());
            }
            let kinds = record
                .inspect::<VisibilitySlot, _>(|builder| builder.kinds().collect::<Vec<_>>())
                .unwrap_or_default();
            for kind in kinds {
                if let Some((_, first)) = declared.iter().find(|(seen, _)| *seen == kind) {
                    return Err(SlotError::SharedVisibilityKind {
                        kind,
                        first: (*first).clone(),
                        second: member.id.clone(),
                    }
                    .into());
                }
                declared.push((kind, &member.id));
            }
        }
    }
    Ok(())
}
