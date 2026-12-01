//! The apps an instance declares: the `clients` section of its discovery
//! document and the apps its domain vouches for.
//!
//! [`BridgeClientsSpec`] is the on-disk form of
//! [`DiscoveryClients`]: per app platform, the app's identifier and the
//! oldest version the instance still supports. An iOS app also names the
//! `https` link its publisher distributes it under; an Android app is
//! downloaded from the instance's bridge release proxy (the
//! `bridge_releases.assets` key [`app_asset`] names) and a desktop app from
//! the harness release feed, so neither names a location. A desktop app with
//! `artifact_dir` is served from that directory on the instance's own disk;
//! one without it from `harness_releases`.
//! Both this section and the [`VouchedApps`] declaration are checked as they
//! are parsed, so a [`BridgeInstanceSpec`](super::BridgeInstanceSpec) read
//! from a services tree never holds a refused value.
//!
//! ```yaml
//! clients:
//!   ios:
//!     app_id: io.example.app
//!     min_version: 1.2.0
//!     link: https://apps.example.com/redeem
//!   android:
//!     app_id: io.example.app
//!     min_version: 1.3.0
//!   windows:
//!     app_id: io.example.desktop
//!     min_version: 0.87.0
//!     artifact_dir: storage/clients/desktop/windows
//!     version: 0.87.0
//! ```
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Deserializer, Serialize};
use systemprompt_models::association::VouchedApps;
use systemprompt_models::bridge::clients::{
    AndroidClient, ClientVersionFloors, DesktopClient, DiscoveryClients, IosClient, app_asset,
    desktop_feed_platform,
};
use systemprompt_models::devices::{AppIdentifier, DevicePlatform};

const IOS_LINK_SCHEME: &str = "https";

/// The phone apps of an instance, per platform. A platform with no app is
/// absent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BridgeClientsSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ios: Option<IosClientSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android: Option<AndroidClientSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<DesktopClientSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos: Option<DesktopClientSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<DesktopClientSpec>,
}

/// The iOS app of an instance and the link it is distributed under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IosClientSpec {
    pub app_id: AppIdentifier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub min_version: Option<semver::Version>,
    pub link: String,
}

/// The Android app of an instance, downloaded from the instance's release
/// proxy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AndroidClientSpec {
    pub app_id: AppIdentifier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub min_version: Option<semver::Version>,
}

/// A desktop app of an instance, downloaded through the harness release
/// feed.
///
/// It is served from `artifact_dir` on the instance's own disk when it
/// is set (the one installer file in it, offered as `version`), else from
/// `harness_releases`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DesktopClientSpec {
    pub app_id: AppIdentifier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub min_version: Option<semver::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>")]
    pub version: Option<semver::Version>,
}

/// Why a [`BridgeClientsSpec`] is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BridgeClientsError {
    #[error("`clients.ios.link` is '{value}': it is not a URL")]
    IosLinkInvalid {
        value: String,
        #[source]
        source: url::ParseError,
    },
    #[error("`clients.ios.link` is '{value}': it must be an https URL with a host")]
    IosLinkNotHttps { value: String },
    #[error(
        "`clients.{platform}.min_version` is '{version}': build metadata ('+...') is ignored by \
         semver precedence, so a minimum version must not carry it"
    )]
    MinVersionBuildMetadata {
        platform: DevicePlatform,
        version: semver::Version,
    },
    #[error(
        "`clients.{platform}.artifact_dir` is set without `version`: the instance cannot name \
         the build it serves"
    )]
    ArtifactVersionMissing { platform: DevicePlatform },
}

impl BridgeClientsSpec {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.ios.is_none()
            && self.android.is_none()
            && self.windows.is_none()
            && self.macos.is_none()
            && self.linux.is_none()
    }

    #[must_use]
    pub const fn desktop(&self, platform: DevicePlatform) -> Option<&DesktopClientSpec> {
        match platform {
            DevicePlatform::Windows => self.windows.as_ref(),
            DevicePlatform::Macos => self.macos.as_ref(),
            DevicePlatform::Linux => self.linux.as_ref(),
            DevicePlatform::Ios | DevicePlatform::Android | DevicePlatform::Unknown => None,
        }
    }

    #[must_use]
    pub const fn declares(&self, platform: DevicePlatform) -> bool {
        match platform {
            DevicePlatform::Ios => self.ios.is_some(),
            DevicePlatform::Android => self.android.is_some(),
            DevicePlatform::Windows | DevicePlatform::Macos | DevicePlatform::Linux => {
                self.desktop(platform).is_some()
            },
            DevicePlatform::Unknown => false,
        }
    }

    pub fn served_assets(&self) -> impl Iterator<Item = (DevicePlatform, &'static str)> + '_ {
        DevicePlatform::ALL
            .into_iter()
            .filter(|platform| self.declares(*platform))
            .filter_map(|platform| app_asset(platform).map(|asset| (platform, asset)))
    }

    pub fn validate(&self) -> Result<(), BridgeClientsError> {
        if let Some(ios) = self.ios.as_ref() {
            validate_ios_link(&ios.link)?;
        }
        if let Some(platform) = DevicePlatform::ALL.into_iter().find(|platform| {
            self.desktop(*platform)
                .is_some_and(|spec| spec.artifact_dir.is_some() && spec.version.is_none())
        }) {
            return Err(BridgeClientsError::ArtifactVersionMissing { platform });
        }
        let floors = self.version_floors();
        DevicePlatform::ALL
            .into_iter()
            .find_map(|platform| {
                floors
                    .floor(platform)
                    .filter(|version| !version.build.is_empty())
                    .map(|version| BridgeClientsError::MinVersionBuildMetadata {
                        platform,
                        version: version.clone(),
                    })
            })
            .map_or(Ok(()), Err)
    }

    #[must_use]
    pub fn to_clients(&self) -> DiscoveryClients {
        DiscoveryClients {
            ios: self.ios.as_ref().map(|ios| IosClient {
                app_id: ios.app_id.clone(),
                min_version: ios.min_version.clone(),
                link: ios.link.clone(),
            }),
            android: self.android.as_ref().map(|android| {
                AndroidClient::served_by_instance(
                    android.app_id.clone(),
                    android.min_version.clone(),
                )
            }),
            windows: self.desktop_client(DevicePlatform::Windows),
            macos: self.desktop_client(DevicePlatform::Macos),
            linux: self.desktop_client(DevicePlatform::Linux),
            attachments: None,
        }
    }

    fn desktop_client(&self, platform: DevicePlatform) -> Option<DesktopClient> {
        self.desktop(platform).and_then(|spec| {
            DesktopClient::served_by_instance(
                platform,
                spec.app_id.clone(),
                spec.min_version.clone(),
            )
        })
    }

    #[must_use]
    pub fn version_floors(&self) -> ClientVersionFloors {
        ClientVersionFloors {
            ios: self.ios.as_ref().and_then(|ios| ios.min_version.clone()),
            android: self
                .android
                .as_ref()
                .and_then(|android| android.min_version.clone()),
            windows: self.windows.as_ref().and_then(|c| c.min_version.clone()),
            macos: self.macos.as_ref().and_then(|c| c.min_version.clone()),
            linux: self.linux.as_ref().and_then(|c| c.min_version.clone()),
        }
    }

    #[must_use]
    pub fn local_artifact(&self, feed_platform: &str) -> Option<(&str, &semver::Version)> {
        desktop_feed_platform(feed_platform)
            .and_then(|platform| self.desktop(platform))
            .and_then(|spec| spec.artifact_dir.as_deref().zip(spec.version.as_ref()))
    }

    #[must_use]
    pub fn serves_desktop_download(&self, feed_platform: &str) -> bool {
        desktop_feed_platform(feed_platform).is_some_and(|platform| self.declares(platform))
    }

    pub fn released_desktops(&self) -> impl Iterator<Item = DevicePlatform> + '_ {
        DevicePlatform::ALL.into_iter().filter(|platform| {
            self.desktop(*platform)
                .is_some_and(|spec| spec.artifact_dir.is_none())
        })
    }

    #[must_use]
    pub fn serves_download(&self, asset: &str) -> bool {
        self.served_assets().any(|(_, served)| served == asset)
    }
}

fn validate_ios_link(link: &str) -> Result<(), BridgeClientsError> {
    let url = url::Url::parse(link).map_err(|source| BridgeClientsError::IosLinkInvalid {
        value: link.to_owned(),
        source,
    })?;
    if url.scheme() == IOS_LINK_SCHEME && url.host_str().is_some_and(|host| !host.is_empty()) {
        Ok(())
    } else {
        Err(BridgeClientsError::IosLinkNotHttps {
            value: link.to_owned(),
        })
    }
}

pub(super) fn deserialize_clients<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BridgeClientsSpec, D::Error> {
    let clients = BridgeClientsSpec::deserialize(deserializer)?;
    clients.validate().map_err(serde::de::Error::custom)?;
    Ok(clients)
}

pub(super) fn deserialize_vouched_apps<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<VouchedApps, D::Error> {
    let apps = VouchedApps::deserialize(deserializer)?;
    apps.validate().map_err(serde::de::Error::custom)?;
    Ok(apps)
}
