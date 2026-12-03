//! What is being updated: the product, its running version and platform, the
//! feed it asks, where downloads are staged and how a verified download is
//! installed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use systemprompt_models::ApiPaths;

use crate::error::UpdateError;
use crate::install::InstallStrategy;

const HARNESS_LATEST: &str = "/v1/harness/latest";
const HARNESS_DOWNLOAD: &str = "/v1/harness/download";
const CHANNEL_MAX_LEN: usize = 32;

#[must_use]
pub fn platform_slug() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", _) => Some("macos"),
        ("windows", _) => Some("windows"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        _ => None,
    }
}

/// The product a feed serves. Each has its own pair of feed paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Product {
    Bridge,
    Harness,
}

impl Product {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bridge => "bridge",
            Self::Harness => systemprompt_models::bridge::host::HostKind::Harness.as_str(),
        }
    }

    #[must_use]
    pub const fn latest_path(self) -> &'static str {
        match self {
            Self::Bridge => ApiPaths::BRIDGE_LATEST,
            Self::Harness => HARNESS_LATEST,
        }
    }

    #[must_use]
    pub const fn download_path(self) -> &'static str {
        match self {
            Self::Bridge => ApiPaths::BRIDGE_DOWNLOAD,
            Self::Harness => HARNESS_DOWNLOAD,
        }
    }
}

/// A release channel name, such as `stable` or `beta`: lowercase ASCII
/// letters, digits, `-` and `_`, so it is safe in a query string as is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel(String);

impl Channel {
    pub fn try_new(name: &str) -> Result<Self, UpdateError> {
        let valid = !name.is_empty()
            && name.len() <= CHANNEL_MAX_LEN
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
        if valid {
            Ok(Self(name.to_owned()))
        } else {
            Err(UpdateError::InvalidChannel {
                name: name.to_owned(),
            })
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Everything the slice needs to know about the install it updates.
#[derive(Debug, Clone)]
pub struct UpdateTarget {
    pub product: Product,
    pub version: String,
    pub platform: String,
    pub base_url: String,
    pub channel: Option<Channel>,
    pub data_dir: PathBuf,
    pub binary_name: String,
    pub install: InstallStrategy,
}

impl UpdateTarget {
    pub fn bridge(
        version: &str,
        base_url: &str,
        data_dir: PathBuf,
        binary_name: &str,
    ) -> Result<Self, UpdateError> {
        Ok(Self {
            product: Product::Bridge,
            version: version.to_owned(),
            platform: platform_slug()
                .ok_or(UpdateError::UnsupportedPlatform)?
                .to_owned(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            channel: None,
            data_dir,
            binary_name: binary_name.to_owned(),
            install: InstallStrategy::native(),
        })
    }

    pub fn harness(
        version: &str,
        base_url: &str,
        channel: Option<Channel>,
        data_dir: PathBuf,
        binary_name: &str,
    ) -> Result<Self, UpdateError> {
        Ok(Self {
            product: Product::Harness,
            version: version.to_owned(),
            platform: platform_slug()
                .ok_or(UpdateError::UnsupportedPlatform)?
                .to_owned(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            channel,
            data_dir,
            binary_name: binary_name.to_owned(),
            install: InstallStrategy::harness(),
        })
    }

    #[must_use]
    pub fn latest_url(&self, fresh: bool) -> String {
        let mut url = format!(
            "{}{}?platform={}",
            self.base_url,
            self.product.latest_path(),
            self.platform
        );
        if let Some(channel) = &self.channel {
            url.push_str("&channel=");
            url.push_str(channel.as_str());
        }
        if fresh {
            url.push_str("&refresh=true");
        }
        url
    }

    #[must_use]
    pub fn download_url(&self) -> String {
        let mut url = format!(
            "{}{}/{}",
            self.base_url,
            self.product.download_path(),
            self.platform
        );
        if let Some(channel) = &self.channel {
            url.push_str("?channel=");
            url.push_str(channel.as_str());
        }
        url
    }

    #[must_use]
    pub fn artifact_path(&self, version: &str) -> PathBuf {
        let suffix = if self.install.is_installer() {
            ".exe"
        } else {
            ""
        };
        self.data_dir
            .join(format!("update-{version}-{}{suffix}", self.platform))
    }
}
