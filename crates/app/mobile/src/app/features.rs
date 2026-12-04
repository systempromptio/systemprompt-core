//! The feature slices this library was built with, and the product features
//! the app adds beside them.
//!
//! Each slice is a Cargo feature of this crate of the same name, which
//! compiles in the harness client slice of that name. A feature crosses the
//! binding as a [`PhoneFeatureId`] over its policy key (`chat`, `runs`, …).
//! A product feature the app adds through `AppFacts::product_features`
//! crosses as a [`ProductFeature`] naming the feature it stands on, so the
//! instance's policy admits it only while that feature is admitted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_harness::client::core::{
    ProductFeature as ClientProductFeature, compiled_features as client_slices,
};
use systemprompt_identifiers::PhoneFeatureId;

/// A feature the app implements beyond the compiled slices, and the feature
/// it stands on (`chat` for attachments or dictation).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ProductFeature {
    pub id: PhoneFeatureId,
    pub requires: Option<PhoneFeatureId>,
}

#[must_use]
#[uniffi::export]
pub fn compiled_features() -> Vec<PhoneFeatureId> {
    client_slices()
}

pub(crate) fn product(features: &[ProductFeature]) -> Vec<ClientProductFeature> {
    features
        .iter()
        .map(|feature| ClientProductFeature {
            id: feature.id.clone(),
            requires: feature.requires.clone(),
        })
        .collect()
}
