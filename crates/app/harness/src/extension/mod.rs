//! What the composition root hands every member, and what members share
//! about the applied instance.
//!
//! The [`SpContext`] the composition root builds (the host id, the accounts,
//! the instance HTTP client, the paths, each extension's own settings and the
//! instance's enablement); the [`ManifestApplier`]s that follow the applied
//! instance and the [`ManifestAppliers`] the sync hands every apply to; the
//! [`BackgroundService`]s the composition root runs as owned tasks; and the
//! enablement policy. The member trait and the slots it fills are
//! [`crate::contract`]'s.
//!
//! Enablement fails closed: [`ExtensionPolicy`] reads the manifest's
//! `host_extensions` entry for this host, and an extension the instance did
//! not list is withheld unless it is required.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod applier;
mod context;
mod enablement;
mod error;
mod policy;
mod service;
mod settings;

pub use applier::{AppliedInstance, ApplyError, ManifestApplier, ManifestAppliers};
pub use context::{HostInfo, SpContext, SpPaths};
pub use enablement::Enablement;
pub use error::ExtensionError;
pub use policy::ExtensionPolicy;
pub use service::BackgroundService;
pub use settings::{ExtensionSettings, SettingsAccess, SettingsError};
pub use systemprompt_engine::run::extension::{
    Contributed, EnabledExtensions, EngineExtension, ExtensionMetadata, ResolveError, Resolved,
};
pub use systemprompt_identifiers::engine::ExtensionId;
pub use systemprompt_identifiers::extension_id;
pub use systemprompt_traits::CancellationToken;
