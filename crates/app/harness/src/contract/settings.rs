//! The settings sections members declare: each section's id, owner and the
//! JSON Schema of its values, stored per extension by the shell's preference
//! store.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use systemprompt_identifiers::ExtensionId;
use systemprompt_identifiers::engine::SettingsSectionId;

use super::error::DeviceSlotError;
use super::resolved::DeviceResolved;
use super::slot::{DeviceSlot, DeviceSlotEntry, SlotOrder, keyed};

/// One settings section a member declares.
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsSection {
    pub id: SettingsSectionId,
    pub owner: ExtensionId,
    // JSON: the JSON Schema the section's values satisfy, rendered by the shell.
    pub schema: Map<String, Value>,
}

/// The sections the admitted members declared, one per id.
#[derive(Debug, Default)]
pub struct SettingsSections(BTreeMap<SettingsSectionId, SettingsSection>);

impl SettingsSections {
    #[must_use]
    pub fn get(&self, id: &SettingsSectionId) -> Option<&SettingsSection> {
        self.0.get(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &SettingsSection> {
        self.0.values()
    }
}

/// A member's settings section declarations.
#[derive(Debug, Default)]
pub struct SettingsSectionsBuilder(Vec<SettingsSection>);

impl SettingsSectionsBuilder {
    pub fn section(&mut self, section: SettingsSection) -> &mut Self {
        self.0.push(section);
        self
    }
}

/// The settings sections slot: an id declared twice is refused.
#[derive(Debug, Clone, Copy)]
pub struct SettingsSectionsSlot;

impl DeviceSlot for SettingsSectionsSlot {
    type Builder = SettingsSectionsBuilder;
    type Built = SettingsSections;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<DeviceSlotEntry<Self::Builder>>,
        _r: &DeviceResolved<'_>,
    ) -> Result<Self::Built, DeviceSlotError> {
        let items = entries.into_iter().flat_map(|entry| {
            let owner = entry.owner;
            entry
                .builder
                .0
                .into_iter()
                .map(move |section| (owner.clone(), section.id.clone(), section))
        });
        let map = keyed("settings section", items)?;
        Ok(SettingsSections(
            map.into_iter()
                .map(|(id, (_, section))| (id, section))
                .collect(),
        ))
    }
}
