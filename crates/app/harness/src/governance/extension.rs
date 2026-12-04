//! The governance extension: required whatever the instance enables. Its engine
//! half observes governed calls for telemetry, its instance half follows the
//! applied instance. The [`Governance`] both serve is the one the composition
//! root built, installed as the engine's Governor and seeded as an
//! `Arc<Governance>`; the tool verdict stays with the Governor.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;
use std::sync::Arc;

use crate::contract::{
    DeviceContributions, EngineExtensionsSlot, ManifestAppliersSlot, SpExtension,
};
use crate::extension::{
    AppliedInstance, ApplyError, EngineExtension, ExtensionId, ExtensionMetadata, ManifestApplier,
};
use systemprompt_engine::run::extension::GovernorObserver;
use systemprompt_identifiers::extension_id;

use crate::governance::control::{Governance, GovernanceTelemetry};

/// The governance extension, id `governance`, required.
///
/// It reads the `Arc<Governance>` the composition root seeds; assembly fails
/// without one.
#[derive(Debug, Clone, Copy, Default)]
pub struct GovernanceExtension;

impl GovernanceExtension {
    pub const ID: ExtensionId = extension_id!("governance");
}

const fn metadata() -> ExtensionMetadata {
    ExtensionMetadata::new(GovernanceExtension::ID, "Governance").mark_required()
}

impl SpExtension for GovernanceExtension {
    fn metadata(&self) -> ExtensionMetadata {
        metadata()
    }

    fn contribute(&self, c: &mut DeviceContributions<'_>) {
        c.requires::<Arc<Governance>>();
        c.slot::<EngineExtensionsSlot>().add_with(|r| {
            let governance = r.get::<Arc<Governance>>()?;
            let engine: Arc<dyn EngineExtension> = Arc::new(GovernanceEngine {
                telemetry: Arc::new(GovernanceTelemetry::new(governance)),
            });
            Ok(engine)
        });
        c.slot::<ManifestAppliersSlot>().add_with(|r| {
            let governance = r.get::<Arc<Governance>>()?;
            let applier: Arc<dyn ManifestApplier> = Arc::new(GovernanceApplier::new(governance));
            Ok(applier)
        });
    }
}

struct GovernanceEngine {
    telemetry: Arc<GovernanceTelemetry>,
}

impl EngineExtension for GovernanceEngine {
    fn metadata(&self) -> ExtensionMetadata {
        metadata()
    }

    fn observer(&self) -> Option<Arc<dyn GovernorObserver>> {
        let telemetry: Arc<dyn GovernorObserver> =
            Arc::<GovernanceTelemetry>::clone(&self.telemetry);
        Some(telemetry)
    }
}

/// Hands every applied instance to [`Governance::apply`] and every clear to
/// [`Governance::clear`].
pub struct GovernanceApplier {
    governance: Arc<Governance>,
}

impl GovernanceApplier {
    pub const fn new(governance: Arc<Governance>) -> Self {
        Self { governance }
    }
}

impl ManifestApplier for GovernanceApplier {
    fn apply(&self, instance: &AppliedInstance) -> Result<(), ApplyError> {
        self.governance.apply(instance).map_err(ApplyError::new)
    }

    fn clear(&self) {
        self.governance.clear();
    }
}

impl fmt::Debug for GovernanceApplier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GovernanceApplier")
            .field("governance", &self.governance)
            .finish()
    }
}
