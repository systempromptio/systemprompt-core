//! Release feed for the desktop harness self-updater.
//!
//! The same resolution as the bridge's feed, over a second set of releases:
//! [`HarnessReleasesSpec::release_feed`] projects the section, for one
//! release channel or none, onto the [`BridgeReleasesSpec`] shape the gateway's
//! feed resolves, so one implementation serves both products. A channel
//! replaces the tag prefix, the pinned version or both; the repository, its
//! token, the assets and the version window are shared by every channel.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::services::gateway::config::BridgeReleasesSpec;

const CHANNEL_NAME_MAX_LEN: usize = 32;

/// Where the harness's releases live and which of them this instance serves.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HarnessReleasesSpec {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_secret: Option<String>,
    #[serde(default = "default_harness_tag_prefix")]
    pub tag_prefix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_version: Option<String>,
    #[serde(default)]
    pub assets: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub min_version: Option<semver::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub max_version: Option<semver::Version>,
    #[serde(default)]
    pub enforce_max: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub channels: BTreeMap<String, ReleaseChannelSpec>,
}

/// One named release channel, such as `canary`: its own tag prefix, its own
/// pinned version, or both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReleaseChannelSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_version: Option<String>,
}

impl ReleaseChannelSpec {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.tag_prefix.is_none() && self.pinned_version.is_none()
    }
}

impl HarnessReleasesSpec {
    #[must_use]
    pub fn release_feed(&self, channel: Option<&str>) -> Option<BridgeReleasesSpec> {
        let base = self.base_feed();
        let Some(name) = channel else {
            return Some(base);
        };
        let spec = self.channels.get(name)?;
        Some(BridgeReleasesSpec {
            tag_prefix: spec.tag_prefix.as_ref().unwrap_or(&base.tag_prefix).clone(),
            pinned_version: spec.pinned_version.clone(),
            ..base
        })
    }

    #[must_use]
    pub fn base_feed(&self) -> BridgeReleasesSpec {
        BridgeReleasesSpec {
            repo: self.repo.clone(),
            token_secret: self.token_secret.clone(),
            tag_prefix: self.tag_prefix.clone(),
            pinned_version: self.pinned_version.clone(),
            assets: self.assets.clone(),
            api_base: self.api_base.clone(),
            min_version: self.min_version.clone(),
            max_version: self.max_version.clone(),
            enforce_max: self.enforce_max,
        }
    }
}

#[must_use]
pub(super) fn is_channel_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= CHANNEL_NAME_MAX_LEN
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn default_harness_tag_prefix() -> String {
    "harness-v".to_owned()
}
