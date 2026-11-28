//! Feature admission: which slices a surface shows, from what was compiled
//! in, the instance's phone member policy and which execution modes the
//! instance offers this surface. A slice's machine is constructed only
//! through a context whose admission names it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use systemprompt_models::bridge::manifest::{PhoneFeature, PhoneMemberPolicy};
use systemprompt_models::sessions::{ExecutionMode, ModeAvailability, ModeAvailabilityReport};

const EVERY_FEATURE: [PhoneFeature; 8] = [
    PhoneFeature::Chat,
    PhoneFeature::Runs,
    PhoneFeature::Approvals,
    PhoneFeature::Inbox,
    PhoneFeature::Documents,
    PhoneFeature::Preferences,
    PhoneFeature::Attachments,
    PhoneFeature::Dictation,
];

/// The features this build compiled in. Attachments and dictation are
/// inputs of the chat composer and are compiled with chat.
#[must_use]
pub fn compiled_features() -> Vec<PhoneFeature> {
    let chat = cfg!(feature = "client-chat");
    [
        (chat, PhoneFeature::Chat),
        (cfg!(feature = "client-runs"), PhoneFeature::Runs),
        (cfg!(feature = "client-approvals"), PhoneFeature::Approvals),
        (cfg!(feature = "client-inbox"), PhoneFeature::Inbox),
        (cfg!(feature = "client-documents"), PhoneFeature::Documents),
        (cfg!(feature = "client-preferences"), PhoneFeature::Preferences),
        (chat, PhoneFeature::Attachments),
        (chat, PhoneFeature::Dictation),
    ]
    .into_iter()
    .filter_map(|(built, feature)| built.then_some(feature))
    .collect()
}

/// What a surface may show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Admission {
    admitted: BTreeSet<PhoneFeature>,
    disabled: BTreeSet<PhoneFeature>,
    missing_required: BTreeSet<PhoneFeature>,
}

/// A machine was asked for on a context whose admission does not name its
/// feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the {0:?} feature is not admitted on this surface")]
pub struct NotAdmitted(pub PhoneFeature);

/// The admitted features. A feature is admitted when it was compiled in,
/// the policy does not disable it (approvals is hidden whenever runs is),
/// and, for chat and its composer inputs, the instance offers this surface
/// the `Remote` mode a phone chat runs in. A feature that was compiled in
/// but is not admitted is reported as disabled; a feature the policy
/// requires that was not compiled in is reported as missing.
#[must_use]
pub fn admit(
    compiled: &[PhoneFeature],
    policy: &PhoneMemberPolicy,
    modes: &ModeAvailabilityReport,
) -> Admission {
    let remote = modes.modes.iter().any(|offer| {
        offer.mode == ExecutionMode::Remote && offer.availability == ModeAvailability::Available
    });
    let built = |feature: PhoneFeature| compiled.contains(&feature);
    let chat = remote && policy.admits(PhoneFeature::Chat, built(PhoneFeature::Chat));
    let mut admission = Admission::default();
    for feature in EVERY_FEATURE {
        let shown = policy.admits(feature, built(feature))
            && match feature {
                PhoneFeature::Chat | PhoneFeature::Attachments | PhoneFeature::Dictation => chat,
                PhoneFeature::Runs
                | PhoneFeature::Approvals
                | PhoneFeature::Inbox
                | PhoneFeature::Documents
                | PhoneFeature::Preferences => true,
            };
        if shown {
            admission.admitted.insert(feature);
        } else if built(feature) {
            admission.disabled.insert(feature);
        }
    }
    admission.missing_required = policy.required().filter(|feature| !built(*feature)).collect();
    admission
}

impl Admission {
    /// The admitted features, in the order of `PhoneFeature`.
    #[must_use]
    pub fn features(&self) -> Vec<PhoneFeature> {
        self.admitted.iter().copied().collect()
    }

    #[must_use]
    pub fn admits(&self, feature: PhoneFeature) -> bool {
        self.admitted.contains(&feature)
    }

    pub fn require(&self, feature: PhoneFeature) -> Result<(), NotAdmitted> {
        if self.admits(feature) {
            Ok(())
        } else {
            Err(NotAdmitted(feature))
        }
    }

    /// Compiled in, but hidden by the instance or by mode availability.
    #[must_use]
    pub fn disabled(&self) -> Vec<PhoneFeature> {
        self.disabled.iter().copied().collect()
    }

    /// Required by the instance, but not compiled into this build: the
    /// instance refuses this build.
    #[must_use]
    pub fn missing_required(&self) -> Vec<PhoneFeature> {
        self.missing_required.iter().copied().collect()
    }
}
