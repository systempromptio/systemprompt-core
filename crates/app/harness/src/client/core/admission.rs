//! Feature admission: which features a surface shows, from what the app
//! offers (the compiled slices and its own product features), the instance's
//! phone member policy and which execution modes the instance offers this
//! surface. A slice's machine is constructed only through a context whose
//! admission names it. Chat stands on the `Remote` mode being offered: a
//! phone starts every session in `Remote` and a chat's first message starts
//! one. A product feature names the feature it stands on and is shown only
//! while that feature is admitted; one whose feature is absent or refused is
//! disabled with it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use systemprompt_identifiers::PhoneFeatureId;
use systemprompt_models::bridge::manifest::{PhoneMemberPolicy, phone_features};
use systemprompt_models::sessions::{ExecutionMode, ModeAvailability, ModeAvailabilityReport};

#[must_use]
pub fn compiled_features() -> Vec<PhoneFeatureId> {
    [
        (cfg!(feature = "client-chat"), phone_features::CHAT),
        (cfg!(feature = "client-runs"), phone_features::RUNS),
        (
            cfg!(feature = "client-approvals"),
            phone_features::APPROVALS,
        ),
        (cfg!(feature = "client-inbox"), phone_features::INBOX),
        (
            cfg!(feature = "client-documents"),
            phone_features::DOCUMENTS,
        ),
        (
            cfg!(feature = "client-preferences"),
            phone_features::PREFERENCES,
        ),
    ]
    .into_iter()
    .filter(|&(built, _)| built)
    .map(|(_, key)| PhoneFeatureId::new(key))
    .collect()
}

/// What a surface may show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Admission {
    admitted: BTreeSet<PhoneFeatureId>,
    disabled: BTreeSet<PhoneFeatureId>,
    missing_required: BTreeSet<PhoneFeatureId>,
}

/// A feature the app implements beyond the compiled slices, and the feature
/// it stands on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductFeature {
    pub id: PhoneFeatureId,
    pub requires: Option<PhoneFeatureId>,
}

/// A machine was asked for on a context whose admission does not name its
/// feature.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the {0} feature is not admitted on this surface")]
pub struct NotAdmitted(pub PhoneFeatureId);

#[must_use]
pub fn admit(
    compiled: &[PhoneFeatureId],
    product: &[ProductFeature],
    policy: &PhoneMemberPolicy,
    modes: &ModeAvailabilityReport,
) -> Admission {
    let remote = modes.modes.iter().any(|offer| {
        offer.mode == ExecutionMode::Remote && offer.availability == ModeAvailability::Available
    });
    let mut admission = Admission::default();
    for feature in compiled {
        let gated = feature.as_str() != phone_features::CHAT || remote;
        admission.decide(feature, gated && policy.admits(feature, true));
    }
    for feature in product
        .iter()
        .filter(|feature| !compiled.contains(&feature.id))
    {
        let stands = feature
            .requires
            .as_ref()
            .is_none_or(|required| admission.admitted.contains(required));
        admission.decide(&feature.id, stands && policy.admits(&feature.id, true));
    }
    admission.missing_required = policy
        .required()
        .filter(|feature| {
            !compiled.contains(feature) && !product.iter().any(|offered| &offered.id == *feature)
        })
        .cloned()
        .collect();
    admission
}

impl Admission {
    fn decide(&mut self, feature: &PhoneFeatureId, shown: bool) {
        if shown {
            self.admitted.insert(feature.clone());
        } else {
            self.disabled.insert(feature.clone());
        }
    }

    #[must_use]
    pub fn features(&self) -> Vec<PhoneFeatureId> {
        self.admitted.iter().cloned().collect()
    }

    #[must_use]
    pub fn admits(&self, feature: &PhoneFeatureId) -> bool {
        self.admitted.contains(feature)
    }

    pub fn require(&self, feature: &PhoneFeatureId) -> Result<(), NotAdmitted> {
        if self.admits(feature) {
            Ok(())
        } else {
            Err(NotAdmitted(feature.clone()))
        }
    }

    #[must_use]
    pub fn disabled(&self) -> Vec<PhoneFeatureId> {
        self.disabled.iter().cloned().collect()
    }

    #[must_use]
    pub fn missing_required(&self) -> Vec<PhoneFeatureId> {
        self.missing_required.iter().cloned().collect()
    }
}
