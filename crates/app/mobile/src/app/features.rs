//! The feature slices this library was built with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_harness::client::core::compiled_features as client_slices;

/// One opt-in feature slice.
///
/// Each is a Cargo feature of this crate of the same name, which compiles in
/// the harness client slice of that name; the variant exists whether or not its
/// slice is compiled in, so the exported shape does not change between builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum Feature {
    Chat,
    Runs,
    Approvals,
    Inbox,
    Documents,
    Preferences,
}

#[must_use]
#[uniffi::export]
pub fn compiled_features() -> Vec<Feature> {
    client_slices()
        .into_iter()
        .filter_map(crate::features::slice)
        .collect()
}
