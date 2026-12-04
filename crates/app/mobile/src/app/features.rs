//! The feature slices this library was built with.
//!
//! Each is a Cargo feature of this crate of the same name, which compiles in
//! the harness client slice of that name. A feature crosses the binding as a
//! [`PhoneFeatureId`] over its policy key (`chat`, `runs`, …), so a product
//! feature the app adds through `AppFacts::product_features` crosses the
//! same way.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_harness::client::core::compiled_features as client_slices;
use systemprompt_identifiers::PhoneFeatureId;

#[must_use]
#[uniffi::export]
pub fn compiled_features() -> Vec<PhoneFeatureId> {
    client_slices()
}

pub(crate) fn admissible(product: &[PhoneFeatureId]) -> Vec<PhoneFeatureId> {
    let mut features = client_slices();
    for feature in product {
        if !features.contains(feature) {
            features.push(feature.clone());
        }
    }
    features
}
