//! Assembly: the admitted members' contributions become the shared values.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::TypeId;

use systemprompt_provider_contracts::Dependencies;

use super::contributions::{
    BuildFn, DeviceContributions, DeviceStanding, ErasedBuilder, InsertFn, Requirement,
};
use super::error::DeviceSlotError;
use super::resolved::DeviceResolved;
use super::slot::{DeviceSlotEntry, SlotOrder};
use crate::extension::SpContext;
use systemprompt_identifiers::engine::ExtensionId;

struct SlotGroup {
    slot: TypeId,
    name: &'static str,
    order: SlotOrder,
    build: BuildFn,
    insert: InsertFn,
    entries: Vec<(DeviceStanding, DeviceSlotEntry<ErasedBuilder>)>,
}

/// Runs every admitted member's provide fns in member order over `seed`,
/// builds each slot once from its entries, inserts each built value as
/// `Arc<S::Built>` owned by its first core contributor (else its first
/// contributor), and checks every member's requirements. `members` holds
/// only admitted members: a withheld member's contributions never reach
/// here.
pub fn assemble(
    ctx: &SpContext,
    seed: Dependencies,
    members: Vec<DeviceContributions<'_>>,
) -> Result<Dependencies, DeviceSlotError> {
    let mut dependencies = seed;
    let mut groups: Vec<SlotGroup> = Vec::new();
    let mut requirements: Vec<(ExtensionId, Requirement)> = Vec::new();
    for member in members {
        let owner = member.owner().clone();
        let standing = member.standing();
        let DeviceContributions {
            provides,
            slots,
            requires,
            ..
        } = member;
        for provide in provides {
            let insert = provide(&DeviceResolved::new(ctx, &dependencies)).map_err(|source| {
                DeviceSlotError::Provide {
                    owner: owner.clone(),
                    source,
                }
            })?;
            insert(&mut dependencies, &owner)?;
        }
        for record in slots {
            let entry = DeviceSlotEntry {
                owner: owner.clone(),
                builder: record.builder,
            };
            match groups.iter_mut().find(|group| group.slot == record.slot) {
                Some(group) => group.entries.push((standing, entry)),
                None => groups.push(SlotGroup {
                    slot: record.slot,
                    name: record.name,
                    order: record.order,
                    build: record.build,
                    insert: record.insert,
                    entries: vec![(standing, entry)],
                }),
            }
        }
        requirements.extend(requires.into_iter().map(|r| (owner.clone(), r)));
    }
    for group in groups {
        build_group(ctx, &mut dependencies, group)?;
    }
    for (owner, requirement) in requirements {
        if !dependencies.contains_type(requirement.type_id) {
            return Err(DeviceSlotError::Unmet {
                owner,
                type_name: requirement.type_name,
            });
        }
    }
    Ok(dependencies)
}

fn build_group(
    ctx: &SpContext,
    dependencies: &mut Dependencies,
    mut group: SlotGroup,
) -> Result<(), DeviceSlotError> {
    let core_owner = group
        .entries
        .iter()
        .find(|(standing, _)| *standing == DeviceStanding::Core)
        .map(|(_, entry)| entry.owner.clone());
    if group.order == SlotOrder::CoreFirst {
        if core_owner.is_none() {
            let owners: Vec<&str> = group
                .entries
                .iter()
                .map(|(_, e)| e.owner.as_str())
                .collect();
            tracing::warn!(
                slot = group.name,
                owners = ?owners,
                "core-first device slot has no admitted core owner; its entries are not built"
            );
            return Ok(());
        }
        group.entries.sort_by_key(|(standing, _)| match standing {
            DeviceStanding::Core => 0u8,
            DeviceStanding::Composition => 1,
        });
    }
    let Some(owner) = core_owner.or_else(|| group.entries.first().map(|(_, e)| e.owner.clone()))
    else {
        return Ok(());
    };
    let entries = group.entries.into_iter().map(|(_, entry)| entry).collect();
    let built = (group.build)(entries, &DeviceResolved::new(ctx, dependencies))?;
    (group.insert)(dependencies, &owner, built)?;
    Ok(())
}
