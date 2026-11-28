//! The member policy an instance signs into the manifest for its phone
//! apps: which feature slices it disables or requires, and the two inputs
//! (attachments, dictation) it may turn off.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// An opt-in feature slice of a phone build. `device` is always present
/// and is not a slice an instance can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneFeature {
    Chat,
    Runs,
    /// Needs `Runs`.
    Approvals,
    Inbox,
    Documents,
    Preferences,
    Attachments,
    Dictation,
}

/// What the instance says of one feature. A feature the policy does not
/// name is left to the build: shown when built in, absent otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureRule {
    /// The app hides the feature even when it was built in.
    Disabled,
    /// A build without the feature is refused by this instance.
    Required,
}

/// A required feature the policy cannot honour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MemberPolicyError {
    #[error("approvals are required but runs are disabled")]
    ApprovalsWithoutRuns,
}

/// The phone member policy (`harness.members`), carried in the signed
/// manifest. An instance can only remove or demand features; it never adds
/// one a build left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "PhoneMemberPolicyWire", into = "PhoneMemberPolicyWire")]
pub struct PhoneMemberPolicy {
    features: BTreeMap<PhoneFeature, FeatureRule>,
}

impl PhoneMemberPolicy {
    /// The policy over `features`. Refused when it requires approvals while
    /// disabling runs, which approvals need.
    pub fn try_new(
        features: impl IntoIterator<Item = (PhoneFeature, FeatureRule)>,
    ) -> Result<Self, MemberPolicyError> {
        let features: BTreeMap<_, _> = features.into_iter().collect();
        if features.get(&PhoneFeature::Approvals) == Some(&FeatureRule::Required)
            && features.get(&PhoneFeature::Runs) == Some(&FeatureRule::Disabled)
        {
            return Err(MemberPolicyError::ApprovalsWithoutRuns);
        }
        Ok(Self { features })
    }

    #[must_use]
    pub fn rule(&self, feature: PhoneFeature) -> Option<FeatureRule> {
        self.features.get(&feature).copied()
    }

    /// Whether a build that includes `built` shows `feature`. Approvals is
    /// hidden whenever runs is.
    #[must_use]
    pub fn admits(&self, feature: PhoneFeature, built: bool) -> bool {
        let shown = built && self.rule(feature) != Some(FeatureRule::Disabled);
        if feature == PhoneFeature::Approvals {
            shown && self.rule(PhoneFeature::Runs) != Some(FeatureRule::Disabled)
        } else {
            shown
        }
    }

    /// The features the instance requires a build to include.
    pub fn required(&self) -> impl Iterator<Item = PhoneFeature> + '_ {
        self.features
            .iter()
            .filter(|(_, rule)| **rule == FeatureRule::Required)
            .map(|(feature, _)| *feature)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PhoneMemberPolicyWire {
    #[serde(default)]
    features: BTreeMap<PhoneFeature, FeatureRule>,
}

impl TryFrom<PhoneMemberPolicyWire> for PhoneMemberPolicy {
    type Error = MemberPolicyError;

    fn try_from(wire: PhoneMemberPolicyWire) -> Result<Self, Self::Error> {
        Self::try_new(wire.features)
    }
}

impl From<PhoneMemberPolicy> for PhoneMemberPolicyWire {
    fn from(policy: PhoneMemberPolicy) -> Self {
        Self {
            features: policy.features,
        }
    }
}
