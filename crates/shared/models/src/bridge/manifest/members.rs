//! The member policy an instance signs into the manifest for its phone
//! apps: which features it disables or requires, each named by its
//! [`PhoneFeatureId`] key, core's slices and a product's own features alike.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::PhoneFeatureId;

/// The policy keys of the feature slices core's phone client compiles. A
/// product names its own features by their own keys; `device` is always
/// present and is not a slice an instance can name.
pub mod phone_features {
    pub const CHAT: &str = "chat";
    pub const RUNS: &str = "runs";
    pub const APPROVALS: &str = "approvals";
    pub const INBOX: &str = "inbox";
    pub const DOCUMENTS: &str = "documents";
    pub const PREFERENCES: &str = "preferences";
}

/// What the instance says of one feature. A feature the policy does not
/// name is left to the build: shown when built in, absent otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureRule {
    Disabled,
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
    features: BTreeMap<PhoneFeatureId, FeatureRule>,
}

impl PhoneMemberPolicy {
    pub fn try_new(
        features: impl IntoIterator<Item = (PhoneFeatureId, FeatureRule)>,
    ) -> Result<Self, MemberPolicyError> {
        let features: BTreeMap<_, _> = features.into_iter().collect();
        let rule = |key: &str| features.get(&PhoneFeatureId::new(key)).copied();
        if rule(phone_features::APPROVALS) == Some(FeatureRule::Required)
            && rule(phone_features::RUNS) == Some(FeatureRule::Disabled)
        {
            return Err(MemberPolicyError::ApprovalsWithoutRuns);
        }
        Ok(Self { features })
    }

    #[must_use]
    pub fn rule(&self, feature: &PhoneFeatureId) -> Option<FeatureRule> {
        self.features.get(feature).copied()
    }

    #[must_use]
    pub fn admits(&self, feature: &PhoneFeatureId, built: bool) -> bool {
        let shown = built && self.rule(feature) != Some(FeatureRule::Disabled);
        if feature.as_str() == phone_features::APPROVALS {
            shown
                && self.rule(&PhoneFeatureId::new(phone_features::RUNS))
                    != Some(FeatureRule::Disabled)
        } else {
            shown
        }
    }

    pub fn required(&self) -> impl Iterator<Item = &PhoneFeatureId> + '_ {
        self.features
            .iter()
            .filter(|(_, rule)| **rule == FeatureRule::Required)
            .map(|(feature, _)| feature)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PhoneMemberPolicyWire {
    #[serde(default)]
    features: BTreeMap<PhoneFeatureId, FeatureRule>,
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
