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

#[cfg(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox",
    feature = "documents",
    feature = "preferences"
))]
mod admitted;
mod ids;
mod shared;
mod state;
#[cfg(any(feature = "chat", feature = "runs"))]
mod stream;
mod surface;
mod watch;

use systemprompt_harness::client::session::Features;
use systemprompt_identifiers::PhoneFeatureId;

#[cfg(any(
    feature = "chat",
    feature = "runs",
    feature = "approvals",
    feature = "inbox",
    feature = "documents",
    feature = "preferences"
))]
pub(crate) use admitted::{admitted, not_admitted};
pub use state::{FeatureFault, FeaturePhase};
pub(crate) use state::{fault, phase};
#[cfg(any(feature = "chat", feature = "runs"))]
pub use stream::{SessionEvent, StreamPhase};
#[cfg(any(feature = "chat", feature = "runs"))]
pub(crate) use stream::{events, stream_phase};
#[cfg(any(feature = "chat", feature = "documents"))]
pub(crate) use surface::call;
pub(crate) use surface::{live, perform};
pub(crate) use watch::watch;
#[cfg(feature = "chat")]
pub(crate) use watch::watch_coalesced;
pub use watch::{COALESCE, Coalescer, FeatureWatch};

use crate::app::App;
use crate::error::MobileError;

/// What the signed-in instance admits on this app: the features to show,
/// and those built in but hidden by its policy.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FeatureAdmission {
    pub admitted: Vec<PhoneFeatureId>,
    pub disabled: Vec<PhoneFeatureId>,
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
            admitted: features.admitted.clone(),
            disabled: features.disabled.clone(),
        }
    }
}
