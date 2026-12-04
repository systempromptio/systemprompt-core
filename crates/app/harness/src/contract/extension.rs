//! The trait an instance-side extension implements.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_engine::run::extension::ExtensionMetadata;

use super::contributions::DeviceContributions;

/// A feature on the instance side of the app.
///
/// `Default`-constructed from the composition's registration list and held as
/// `dyn SpExtension`. `contribute` only stores: it provides the values the
/// member shares with its shell half and with other members, and fills the
/// device slots (engine extensions, manifest appliers, background services,
/// destinations, settings sections, run executors, client calls). Nothing it
/// contributes runs until the composition assembles the resolved members,
/// each after the members it depends on. An engine extension it adds carries
/// its own id.
pub trait SpExtension: Send + Sync + 'static {
    fn metadata(&self) -> ExtensionMetadata;

    fn contribute(&self, c: &mut DeviceContributions<'_>);
}
