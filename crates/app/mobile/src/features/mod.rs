//! The features this app may show, and what every feature surface shares.
//!
//! A feature is shown when this library was built with it and the
//! signed-in instance's policy admits it on this surface; the app builds its
//! navigation from [`FeatureAdmission`], which every `SessionSnapshot`
//! carries as `features` once a manifest is applied (the same value
//! `App::feature_admission` reads), so one session listener drives it. A
//! feature surface is constructed only once admission names its feature, so a
//! feature the build or the policy leaves out is refused with
//! [`MobileError::FeatureNotAdmitted`].
//!
//! Every surface reports its machine's state as a snapshot record and a
//! change callback registered with `watch`, which returns the
//! [`FeatureWatch`] that keeps it registered. Snapshots are the machine's
//! facts in the binding's types; nothing is grouped, formatted or selected
//! for a screen here.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod ids;
mod shared;
mod state;
#[cfg(any(feature = "chat", feature = "runs"))]
mod stream;
#[cfg(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox",
    feature = "documents",
    feature = "preferences"
))]
mod surface;
mod watch;

use systemprompt_harness::client::session::Features;
use systemprompt_models::bridge::manifest::PhoneFeature;

pub use state::{FeatureFault, FeaturePhase};
pub(crate) use state::{fault, phase};
#[cfg(any(feature = "chat", feature = "runs"))]
pub use stream::{SessionEvent, StreamPhase};
#[cfg(any(feature = "chat", feature = "runs"))]
pub(crate) use stream::{events, stream_phase};
#[cfg(any(feature = "chat", feature = "documents"))]
pub(crate) use surface::call;
#[cfg(any(feature = "chat", feature = "runs", feature = "documents"))]
pub(crate) use surface::live;
#[cfg(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox",
    feature = "documents",
    feature = "preferences"
))]
pub(crate) use surface::{admitted, not_admitted, perform};
pub use watch::FeatureWatch;
pub(crate) use watch::watch;

use crate::app::{App, Feature};
use crate::error::MobileError;

/// What the signed-in instance admits on this app: the features to show,
/// and those built in but hidden by its policy.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeatureAdmission {
    pub admitted: Vec<Feature>,
    pub disabled: Vec<Feature>,
}

#[uniffi::export]
impl App {
    pub fn feature_admission(&self) -> Result<FeatureAdmission, MobileError> {
        let context = self.signed_in()?.context()?;
        let admission = context.admission();
        Ok(FeatureAdmission::of(&Features {
            admitted: admission.features(),
            disabled: admission.disabled(),
        }))
    }
}

impl FeatureAdmission {
    pub(crate) fn of(features: &Features) -> Self {
        Self {
            admitted: built(features.admitted.clone()),
            disabled: built(features.disabled.clone()),
        }
    }
}

pub(crate) fn built(features: Vec<PhoneFeature>) -> Vec<Feature> {
    features
        .into_iter()
        .filter_map(slice)
        .filter(|feature| compiled(*feature))
        .collect()
}

const fn compiled(feature: Feature) -> bool {
    match feature {
        Feature::Chat => cfg!(feature = "chat"),
        Feature::Runs => cfg!(feature = "runs"),
        Feature::Approvals => cfg!(feature = "approvals"),
        Feature::Inbox => cfg!(feature = "inbox"),
        Feature::Documents => cfg!(feature = "documents"),
        Feature::Preferences => cfg!(feature = "preferences"),
    }
}

pub(crate) const fn slice(feature: PhoneFeature) -> Option<Feature> {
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
