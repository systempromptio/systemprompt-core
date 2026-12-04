//! The device composition's contribution contract.
//!
//! A member is an [`SpExtension`], named in the composition's list of
//! [`SpExtensionRegistration`]s and resolved into [`SpExtensions`], whose
//! `assemble` collects every member's contributions. A member fills
//! capability-owned [`DeviceSlot`]s and provides shared values
//! through [`DeviceContributions`]; nothing it contributes runs until the
//! composition calls [`fn@assemble`] over the admitted members, so a disabled
//! member's contributions are dropped before any provide fn or slot build
//! runs. [`fn@assemble`] runs every provide fn in member order, builds each
//! slot once from its entries (core members first for a
//! [`SlotOrder::CoreFirst`] slot, then composition order) and inserts the built
//! value into the [`Dependencies`] as `Arc<S::Built>` through the
//! duplicate-checked `provide`; a consumer reads it with
//! [`DeviceResolved::get`].
//!
//! The shape mirrors the server's `Slot` contract, which the device cannot
//! use: its resolution reaches the server kernel's database and background
//! tasks. The slots core owns are [`EngineExtensionsSlot`],
//! [`ManifestAppliersSlot`], [`BackgroundServicesSlot`],
//! [`DestinationsSlot`], [`SettingsSectionsSlot`], [`RunExecutorsSlot`] and
//! [`ClientCallsSlot`]; a member reaches every one through
//! [`SpExtension::contribute`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod appliers;
mod assemble;
mod calls;
mod contributions;
mod destinations;
mod discovery;
mod engine;
mod error;
mod executors;
mod extension;
mod register;
mod resolved;
mod services;
mod settings;
mod slot;

pub use appliers::{ManifestAppliersBuilder, ManifestAppliersSlot};
pub use assemble::assemble;
pub use calls::{CallAudience, ClientCallDecl, ClientCalls, ClientCallsBuilder, ClientCallsSlot};
pub use contributions::{DeviceContributions, DeviceStanding};
pub use destinations::{
    DestinationCatalog, DestinationDecl, DestinationResolver, DestinationTarget,
    DestinationsBuilder, DestinationsSlot,
};
pub use discovery::SpExtensions;
pub use engine::{EngineExtensions, EngineExtensionsBuilder, EngineExtensionsSlot};
pub use error::{DeviceSlotError, ProvideError};
pub use executors::{
    RunExecutor, RunExecutorError, RunExecutors, RunExecutorsBuilder, RunExecutorsSlot, RunHandle,
    RunRequest,
};
pub use extension::SpExtension;
pub use register::SpExtensionRegistration;
pub use resolved::DeviceResolved;
pub use services::{BackgroundServices, BackgroundServicesBuilder, BackgroundServicesSlot};
pub use settings::{
    SettingsSection, SettingsSections, SettingsSectionsBuilder, SettingsSectionsSlot,
};
pub use slot::{DeviceSlot, DeviceSlotEntry, SlotOrder};
pub use systemprompt_provider_contracts::{Dependencies, MissingDependency};
