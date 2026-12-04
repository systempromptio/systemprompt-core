//! Long-running work members contribute, which the composition root runs
//! as owned tasks.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use systemprompt_engine::run::extension::Contributed;

use super::error::{DeviceSlotError, ProvideError};
use super::resolved::DeviceResolved;
use super::slot::{Deferred, DeviceSlot, DeviceSlotEntry, SlotOrder, resolved};
use crate::extension::BackgroundService;

/// The services the admitted members contributed, each with its owner, in
/// composition order.
#[derive(Clone, Default)]
pub struct BackgroundServices(Vec<Contributed<Arc<dyn BackgroundService>>>);

impl BackgroundServices {
    pub fn iter(&self) -> impl Iterator<Item = &Contributed<Arc<dyn BackgroundService>>> {
        self.0.iter()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for BackgroundServices {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|service| service.item.name()))
            .finish()
    }
}

/// A member's services.
#[derive(Default)]
pub struct BackgroundServicesBuilder(Vec<Deferred<Arc<dyn BackgroundService>>>);

impl BackgroundServicesBuilder {
    pub fn add(&mut self, service: Arc<dyn BackgroundService>) -> &mut Self {
        self.0.push(Deferred::Ready(service));
        self
    }

    pub fn add_with<F>(&mut self, build: F) -> &mut Self
    where
        F: FnOnce(&DeviceResolved<'_>) -> Result<Arc<dyn BackgroundService>, ProvideError>
            + Send
            + 'static,
    {
        self.0.push(Deferred::later(build));
        self
    }
}

impl fmt::Debug for BackgroundServicesBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("BackgroundServicesBuilder")
            .field(&self.0.len())
            .finish()
    }
}

/// The background services slot.
#[derive(Debug, Clone, Copy)]
pub struct BackgroundServicesSlot;

impl DeviceSlot for BackgroundServicesSlot {
    type Builder = BackgroundServicesBuilder;
    type Built = BackgroundServices;
    const ORDER: SlotOrder = SlotOrder::Composition;

    fn build(
        entries: Vec<DeviceSlotEntry<Self::Builder>>,
        r: &DeviceResolved<'_>,
    ) -> Result<Self::Built, DeviceSlotError> {
        let mut services = Vec::new();
        for entry in entries {
            let owner = entry.owner;
            services.extend(
                resolved(&owner, entry.builder.0, r)?
                    .into_iter()
                    .map(|item| Contributed {
                        extension: owner.clone(),
                        item,
                    }),
            );
        }
        Ok(BackgroundServices(services))
    }
}
