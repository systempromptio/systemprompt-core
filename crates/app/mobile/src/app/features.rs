//! The feature slices this library was built with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_harness::client::core::compiled_features as client_slices;
use systemprompt_models::bridge::manifest::PhoneFeature;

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

const fn slice_of(feature: PhoneFeature) -> Option<Feature> {
    match feature {
        PhoneFeature::Chat => Some(Feature::Chat),
        PhoneFeature::Runs => Some(Feature::Runs),
        PhoneFeature::Approvals => Some(Feature::Approvals),
        PhoneFeature::Inbox => Some(Feature::Inbox),
        PhoneFeature::Documents => Some(Feature::Documents),
        PhoneFeature::Preferences => Some(Feature::Preferences),
        PhoneFeature::Attachments | PhoneFeature::Dictation => None,
    }
}

/// A feature the instance's applied policy admits or disables on this
/// surface: a feature slice, or one of chat's two capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum AdmittedFeature {
    Chat,
    Runs,
    Approvals,
    Inbox,
    Documents,
    Preferences,
    Attachments,
    Dictation,
}

impl From<PhoneFeature> for AdmittedFeature {
    fn from(feature: PhoneFeature) -> Self {
        match feature {
            PhoneFeature::Chat => Self::Chat,
            PhoneFeature::Runs => Self::Runs,
            PhoneFeature::Approvals => Self::Approvals,
            PhoneFeature::Inbox => Self::Inbox,
            PhoneFeature::Documents => Self::Documents,
            PhoneFeature::Preferences => Self::Preferences,
            PhoneFeature::Attachments => Self::Attachments,
            PhoneFeature::Dictation => Self::Dictation,
        }
    }
}

pub(crate) fn admitted(features: &[PhoneFeature]) -> Vec<AdmittedFeature> {
    features
        .iter()
        .copied()
        .map(AdmittedFeature::from)
        .collect()
}

pub(crate) const fn phone_feature(feature: Feature) -> PhoneFeature {
    match feature {
        Feature::Chat => PhoneFeature::Chat,
        Feature::Runs => PhoneFeature::Runs,
        Feature::Approvals => PhoneFeature::Approvals,
        Feature::Inbox => PhoneFeature::Inbox,
        Feature::Documents => PhoneFeature::Documents,
        Feature::Preferences => PhoneFeature::Preferences,
    }
}

#[must_use]
#[uniffi::export]
pub fn compiled_features() -> Vec<Feature> {
    client_slices().into_iter().filter_map(slice_of).collect()
}
