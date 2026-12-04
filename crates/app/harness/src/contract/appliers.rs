//! The manifest appliers members contribute, gathered per member with its
//! metadata so the applied instance's enablement admits or clears each. The
//! metadata comes from the roster of resolved members the composition seeds
//! before assembly.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_engine::run::extension::{ExtensionMetadata, Resolved};
use systemprompt_identifiers::engine::ExtensionId;

use super::error::{DeviceSlotError, ProvideError};
use super::resolved::DeviceResolved;
use super::slot::{Deferred, DeviceSlot, DeviceSlotEntry, SlotOrder, resolved};
use crate::extension::{ManifestApplier, ManifestAppliers};

#[derive(Debug, Clone, Default)]
pub(crate) struct MemberRoster(Vec<ExtensionMetadata>);

impl MemberRoster {
    pub(crate) const fn new(members: Vec<ExtensionMetadata>) -> Self {
        Self(members)
    }

    fn metadata(&self, owner: &ExtensionId) -> Option<&ExtensionMetadata> {
        self.0.iter().find(|metadata| &metadata.id == owner)
    }
}

/// A member's manifest appliers.
#[derive(Default)]
pub struct ManifestAppliersBuilder(Vec<Deferred<Arc<dyn ManifestApplier>>>);

impl ManifestAppliersBuilder {
    pub fn add(&mut self, applier: Arc<dyn ManifestApplier>) -> &mut Self {
        self.0.push(Deferred::Ready(applier));
        self
    }

    pub fn add_with<F>(&mut self, build: F) -> &mut Self
    where
        F: FnOnce(&DeviceResolved<'_>) -> Result<Arc<dyn ManifestApplier>, ProvideError>
            + Send
            + 'static,
    {
        self.0.push(Deferred::later(build));
        self
    }
}

impl fmt::Debug for ManifestAppliersBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ManifestAppliersBuilder")
            .field(&self.0.len())
            .finish()
    }
}

/// The manifest appliers slot: a contributing member the composition did
/// not resolve is refused.
#[derive(Debug, Clone, Copy)]
pub struct ManifestAppliersSlot;

impl DeviceSlot for ManifestAppliersSlot {
    type Builder = ManifestAppliersBuilder;
    type Built = ManifestAppliers;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<DeviceSlotEntry<Self::Builder>>,
        r: &DeviceResolved<'_>,
    ) -> Result<Self::Built, DeviceSlotError> {
        let roster = r.dependencies().get::<MemberRoster>()?;
        let mut members = Vec::with_capacity(entries.len());
        for entry in entries {
            let metadata = roster.metadata(&entry.owner).cloned().ok_or_else(|| {
                DeviceSlotError::Unlisted {
                    owner: entry.owner.clone(),
                }
            })?;
            members.push(Resolved {
                metadata,
                value: resolved(&entry.owner, entry.builder.0, r)?,
            });
        }
        Ok(ManifestAppliers::new(members, r.ctx().enablement.clone()))
    }
}
