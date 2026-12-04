//! Building every registered instance-side extension and assembling its
//! contributions, each member after the members it depends on.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_engine::run::extension::{EnabledExtensions, Resolved, admitted, resolve};
use systemprompt_identifiers::engine::ExtensionId;
use systemprompt_provider_contracts::Dependencies;

use super::appliers::MemberRoster;
use super::assemble::assemble;
use super::contributions::{DeviceContributions, DeviceStanding};
use super::error::DeviceSlotError;
use super::extension::SpExtension;
use super::register::SpExtensionRegistration;
use crate::extension::{ExtensionError, SpContext};

type Entry = Resolved<Arc<dyn SpExtension>>;

/// The resolved instance-side extensions, highest priority first.
///
/// One per id, the highest priority shadowing the rest, dependencies present
/// and acyclic. [`SpExtensions::assemble`] collects every member's
/// contributions, each after the members it depends on, so a value a member
/// reads in a provide fn is already provided.
#[derive(Clone, Default)]
pub struct SpExtensions {
    entries: Vec<Entry>,
    standings: Vec<(ExtensionId, DeviceStanding)>,
}

impl SpExtensions {
    pub fn from_registrations(
        registrations: &[SpExtensionRegistration],
    ) -> Result<Self, ExtensionError> {
        let built = registrations
            .iter()
            .map(|registration| (registration.factory)());
        let mut extensions = Self::from_extensions(built)?;
        extensions.standings = registrations
            .iter()
            .map(|registration| (registration.id.clone(), registration.standing))
            .collect();
        tracing::info!(
            count = extensions.entries.len(),
            "instance-side extensions registered"
        );
        Ok(extensions)
    }

    pub fn from_extensions(
        extensions: impl IntoIterator<Item = Arc<dyn SpExtension>>,
    ) -> Result<Self, ExtensionError> {
        let candidates = extensions.into_iter().map(|value| Resolved {
            metadata: value.metadata(),
            value,
        });
        Ok(Self {
            entries: resolve(candidates)?,
            standings: Vec::new(),
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn admitted(&self, enabled: Option<&EnabledExtensions>) -> Vec<&Entry> {
        admitted(&self.entries, enabled)
    }

    pub fn assemble(
        &self,
        ctx: &SpContext,
        mut seed: Dependencies,
    ) -> Result<Dependencies, DeviceSlotError> {
        seed.insert(MemberRoster::new(
            self.entries
                .iter()
                .map(|entry| entry.metadata.clone())
                .collect(),
        ));
        let members = self
            .dependencies_first()
            .into_iter()
            .map(|entry| {
                let id = entry.metadata.id.clone();
                let standing = self.standing(&id);
                let mut contributions = DeviceContributions::new(ctx, id, standing);
                entry.value.contribute(&mut contributions);
                contributions
            })
            .collect();
        assemble(ctx, seed, members)
    }
}

impl SpExtensions {
    fn standing(&self, id: &ExtensionId) -> DeviceStanding {
        self.standings
            .iter()
            .find(|(registered, _)| registered == id)
            .map_or(DeviceStanding::Composition, |(_, standing)| *standing)
    }

    fn dependencies_first(&self) -> Vec<&Entry> {
        let mut ordered = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            self.place(entry, &mut ordered);
        }
        ordered
    }

    fn place<'a>(&'a self, entry: &'a Entry, ordered: &mut Vec<&'a Entry>) {
        if ordered
            .iter()
            .any(|placed| placed.metadata.id == entry.metadata.id)
        {
            return;
        }
        for dependency in &entry.metadata.dependencies {
            if let Some(target) = self
                .entries
                .iter()
                .find(|candidate| &candidate.metadata.id == dependency)
            {
                self.place(target, ordered);
            }
        }
        ordered.push(entry);
    }
}

impl fmt::Debug for SpExtensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.entries.iter().map(|entry| &entry.metadata))
            .finish()
    }
}
