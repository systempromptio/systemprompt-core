//! The engine halves members contribute: each member's engine extensions,
//! built once at assembly and resolved into the engine's extension set.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_engine::run::extension::{EngineExtension, ExtensionSet, ResolveError};

use super::error::{DeviceSlotError, ProvideError};
use super::resolved::DeviceResolved;
use super::slot::{Deferred, DeviceSlot, DeviceSlotEntry, SlotOrder, resolved};

/// The engine extensions the admitted members contributed, in composition
/// order.
#[derive(Clone, Default)]
pub struct EngineExtensions(Vec<Arc<dyn EngineExtension>>);

impl EngineExtensions {
    pub fn iter(&self) -> impl Iterator<Item = &Arc<dyn EngineExtension>> {
        self.0.iter()
    }

    pub fn resolve(&self) -> Result<ExtensionSet, ResolveError> {
        ExtensionSet::resolve(self.0.iter().cloned())
    }
}

impl fmt::Debug for EngineExtensions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|extension| extension.metadata().id))
            .finish()
    }
}

/// A member's engine extensions.
#[derive(Default)]
pub struct EngineExtensionsBuilder(Vec<Deferred<Arc<dyn EngineExtension>>>);

impl EngineExtensionsBuilder {
    pub fn add(&mut self, extension: Arc<dyn EngineExtension>) -> &mut Self {
        self.0.push(Deferred::Ready(extension));
        self
    }

    pub fn add_with<F>(&mut self, build: F) -> &mut Self
    where
        F: FnOnce(&DeviceResolved<'_>) -> Result<Arc<dyn EngineExtension>, ProvideError>
            + Send
            + 'static,
    {
        self.0.push(Deferred::later(build));
        self
    }
}

impl fmt::Debug for EngineExtensionsBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("EngineExtensionsBuilder")
            .field(&self.0.len())
            .finish()
    }
}

/// The engine extensions slot.
#[derive(Debug, Clone, Copy)]
pub struct EngineExtensionsSlot;

impl DeviceSlot for EngineExtensionsSlot {
    type Builder = EngineExtensionsBuilder;
    type Built = EngineExtensions;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<DeviceSlotEntry<Self::Builder>>,
        r: &DeviceResolved<'_>,
    ) -> Result<Self::Built, DeviceSlotError> {
        let mut extensions = Vec::new();
        for entry in entries {
            extensions.extend(resolved(&entry.owner, entry.builder.0, r)?);
        }
        Ok(EngineExtensions(extensions))
    }
}
