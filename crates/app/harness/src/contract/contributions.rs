//! What one member contributes: provide fns, slot builders and the values
//! it requires, stored until assembly.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::any::{Any, TypeId, type_name};
use std::sync::Arc;

use systemprompt_identifiers::engine::ExtensionId;
use systemprompt_provider_contracts::{Dependencies, DuplicateDependency};

use super::error::{DeviceSlotError, ProvideError};
use super::resolved::DeviceResolved;
use super::slot::{DeviceSlot, DeviceSlotEntry, SlotOrder};
use crate::extension::SpContext;

pub(super) type ErasedBuilder = Box<dyn Any + Send>;
pub(super) type ErasedBuilt = Arc<dyn Any + Send + Sync>;
type ProvideFn =
    Box<dyn FnOnce(&DeviceResolved<'_>) -> Result<Provided, ProvideError> + Send + 'static>;
pub(super) type Provided =
    Box<dyn FnOnce(&mut Dependencies, &ExtensionId) -> Result<(), DuplicateDependency> + Send>;
pub(super) type BuildFn = fn(
    Vec<DeviceSlotEntry<ErasedBuilder>>,
    &DeviceResolved<'_>,
) -> Result<ErasedBuilt, DeviceSlotError>;
pub(super) type InsertFn =
    fn(&mut Dependencies, &ExtensionId, ErasedBuilt) -> Result<(), DuplicateDependency>;

/// Whether a member is one of core's own or one the composer added; a
/// [`SlotOrder::CoreFirst`] slot reads core members' entries first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStanding {
    Core,
    Composition,
}

pub(super) struct SlotRecord {
    pub(super) slot: TypeId,
    pub(super) name: &'static str,
    pub(super) order: SlotOrder,
    pub(super) builder: ErasedBuilder,
    pub(super) build: BuildFn,
    pub(super) insert: InsertFn,
}

pub(super) struct Requirement {
    pub(super) type_id: TypeId,
    pub(super) type_name: &'static str,
}

/// One member's contributions, filled by its `contribute` and consumed by
/// [`assemble`](super::assemble). Every method only stores.
pub struct DeviceContributions<'a> {
    ctx: &'a SpContext,
    owner: ExtensionId,
    standing: DeviceStanding,
    pub(super) provides: Vec<ProvideFn>,
    pub(super) slots: Vec<SlotRecord>,
    pub(super) requires: Vec<Requirement>,
}

impl<'a> DeviceContributions<'a> {
    #[must_use]
    pub const fn new(ctx: &'a SpContext, owner: ExtensionId, standing: DeviceStanding) -> Self {
        Self {
            ctx,
            owner,
            standing,
            provides: Vec::new(),
            slots: Vec::new(),
            requires: Vec::new(),
        }
    }

    #[must_use]
    pub const fn ctx(&self) -> &'a SpContext {
        self.ctx
    }

    #[must_use]
    pub const fn owner(&self) -> &ExtensionId {
        &self.owner
    }

    #[must_use]
    pub const fn standing(&self) -> DeviceStanding {
        self.standing
    }

    pub fn provide<T, F>(&mut self, f: F) -> &mut Self
    where
        T: Send + Sync + 'static,
        F: FnOnce(&DeviceResolved<'_>) -> Result<Arc<T>, ProvideError> + Send + 'static,
    {
        self.provides.push(Box::new(move |resolved| {
            let value = f(resolved)?;
            let insert: Provided =
                Box::new(move |dependencies, owner| dependencies.provide(&kernel_id(owner), value));
            Ok(insert)
        }));
        self
    }

    pub fn slot<S: DeviceSlot>(&mut self) -> &mut S::Builder {
        let slot = TypeId::of::<S>();
        let index = if let Some(index) = self.slots.iter().position(|record| record.slot == slot) {
            index
        } else {
            self.slots.push(SlotRecord {
                slot,
                name: type_name::<S>(),
                order: S::ORDER,
                builder: Box::new(S::Builder::default()),
                build: build_erased::<S>,
                insert: insert_erased::<S>,
            });
            self.slots.len() - 1
        };
        let builder = self.slots[index].builder.downcast_mut::<S::Builder>();
        builder.unwrap_or_else(|| unreachable!("a slot record holds its own slot's builder"))
    }

    pub fn requires<T: Send + Sync + 'static>(&mut self) -> &mut Self {
        self.requires.push(Requirement {
            type_id: TypeId::of::<T>(),
            type_name: type_name::<T>(),
        });
        self
    }
}

impl std::fmt::Debug for DeviceContributions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceContributions")
            .field("owner", &self.owner)
            .field("standing", &self.standing)
            .field("provides", &self.provides.len())
            .field(
                "slots",
                &self.slots.iter().map(|s| s.name).collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

pub(super) fn kernel_id(owner: &ExtensionId) -> systemprompt_identifiers::ExtensionId {
    systemprompt_identifiers::ExtensionId::new(owner.as_str())
}

fn build_erased<S: DeviceSlot>(
    entries: Vec<DeviceSlotEntry<ErasedBuilder>>,
    r: &DeviceResolved<'_>,
) -> Result<ErasedBuilt, DeviceSlotError> {
    let typed = entries
        .into_iter()
        .filter_map(|entry| {
            entry
                .builder
                .downcast::<S::Builder>()
                .ok()
                .map(|builder| DeviceSlotEntry {
                    owner: entry.owner,
                    builder: *builder,
                })
        })
        .collect();
    let built: Arc<S::Built> = Arc::new(S::build(typed, r)?);
    Ok(built)
}

fn insert_erased<S: DeviceSlot>(
    dependencies: &mut Dependencies,
    owner: &ExtensionId,
    built: ErasedBuilt,
) -> Result<(), DuplicateDependency> {
    match built.downcast::<S::Built>() {
        Ok(value) => dependencies.provide::<Arc<S::Built>>(&kernel_id(owner), Arc::new(value)),
        Err(_) => unreachable!("a slot's build function returns its own built type"),
    }
}
