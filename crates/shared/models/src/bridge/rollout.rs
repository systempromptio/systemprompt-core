//! The staged rollout a release feed carries beside a release.
//!
//! A release may reach some organizations and a share of the installs first.
//! The publisher puts a `rollout.json` beside the release's assets (the shape
//! of [`ReleaseRollout`]); the gateway reads it, checks it names the release
//! it sits beside and serves it on the manifest's `rollout` field. The
//! decision whether an install receives the release is the install's own:
//! nothing about the person or the account leaves the device.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

pub const ROLLOUT_FILE: &str = "rollout.json";
pub const ROLLOUT_PERCENT_MAX: u8 = 100;

/// Who receives the release a feed offers, and whether it is held back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseRollout {
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orgs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
}

/// Why a rollout cannot be published with, or served for, a release.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RolloutProblem {
    #[error(
        "not a rollout: {{ \"version\": string, \"orgs\"?: string[], \"percent\"?: 0 to 100, \"hold\"?: bool }}"
    )]
    NotARollout,
    #[error("it is for {found}, not {expected}")]
    OtherVersion { found: String, expected: String },
    #[error("the percentage {0} is above 100")]
    PercentOutOfRange(u8),
    #[error("an organization name is empty")]
    EmptyOrganization,
}

impl ReleaseRollout {
    pub fn parse(text: &str, version: &str) -> Result<Self, RolloutProblem> {
        let rollout: Self =
            serde_json::from_str(text).map_err(|_invalid| RolloutProblem::NotARollout)?;
        rollout.check(version)?;
        Ok(rollout)
    }

    pub fn check(&self, version: &str) -> Result<(), RolloutProblem> {
        if self.version.is_empty() {
            return Err(RolloutProblem::NotARollout);
        }
        if self.version != version {
            return Err(RolloutProblem::OtherVersion {
                found: self.version.clone(),
                expected: version.to_owned(),
            });
        }
        if let Some(percent) = self.percent.filter(|p| *p > ROLLOUT_PERCENT_MAX) {
            return Err(RolloutProblem::PercentOutOfRange(percent));
        }
        if self.orgs.iter().flatten().any(String::is_empty) {
            return Err(RolloutProblem::EmptyOrganization);
        }
        Ok(())
    }

    #[must_use]
    pub const fn names_no_one(&self) -> bool {
        self.orgs.is_none() && self.percent.is_none()
    }
}
