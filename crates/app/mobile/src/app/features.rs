//! The feature slices this library was built with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// One opt-in feature slice. Each is a Cargo feature of this crate of the
/// same name; the variant exists whether or not its slice is compiled in, so
/// the exported shape does not change between builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum Feature {
    Chat,
    Runs,
    Approvals,
    Inbox,
    Documents,
    Preferences,
}

const COMPILED: &[(Feature, bool)] = &[
    (Feature::Chat, cfg!(feature = "chat")),
    (Feature::Runs, cfg!(feature = "runs")),
    (Feature::Approvals, cfg!(feature = "approvals")),
    (Feature::Inbox, cfg!(feature = "inbox")),
    (Feature::Documents, cfg!(feature = "documents")),
    (Feature::Preferences, cfg!(feature = "preferences")),
];

/// The features compiled into this library, in a fixed order. The app builds
/// its navigation from this list; a later stage narrows it by the instance's
/// policy.
#[must_use]
#[uniffi::export]
pub fn compiled_features() -> Vec<Feature> {
    COMPILED
        .iter()
        .filter(|(_, compiled)| *compiled)
        .map(|(feature, _)| *feature)
        .collect()
}
