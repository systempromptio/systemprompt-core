//! What a provide fn and a slot build read: the context and the values
//! provided so far.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_provider_contracts::{Dependencies, MissingDependency};

use crate::extension::SpContext;

/// The device context and the values the composition seeded and members
/// provided so far, found by type.
#[derive(Clone, Copy)]
pub struct DeviceResolved<'a> {
    ctx: &'a SpContext,
    dependencies: &'a Dependencies,
}

impl<'a> DeviceResolved<'a> {
    #[must_use]
    pub const fn new(ctx: &'a SpContext, dependencies: &'a Dependencies) -> Self {
        Self { ctx, dependencies }
    }

    pub fn get<T: Clone + Send + Sync + 'static>(&self) -> Result<T, MissingDependency> {
        self.dependencies.get::<T>().cloned()
    }

    pub fn get_arc<T: Send + Sync + 'static>(&self) -> Result<Arc<T>, MissingDependency> {
        self.dependencies.get_arc::<T>()
    }

    #[must_use]
    pub const fn ctx(&self) -> &'a SpContext {
        self.ctx
    }

    #[must_use]
    pub const fn dependencies(&self) -> &'a Dependencies {
        self.dependencies
    }
}

impl std::fmt::Debug for DeviceResolved<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceResolved")
            .field("dependencies", &self.dependencies.len())
            .finish_non_exhaustive()
    }
}
