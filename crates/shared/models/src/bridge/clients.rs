//! The native apps an instance offers, as its discovery document lists them.
//!
//! [`DiscoveryClients`] is the `clients` section of
//! [`BridgeDiscovery`](crate::bridge::instance::BridgeDiscovery): per phone
//! platform, the app's identifier, the oldest version the instance still
//! supports and where to get the app. An Android app is downloaded from the
//! instance itself, through the bridge release feed asset [`app_asset`]
//! names; a desktop (Windows, macOS, Linux) app through the harness release
//! feed (`GET /v1/harness/latest` and `/v1/harness/download/{platform}`),
//! whose platform key [`desktop_feed_platform`] reads; an iOS app is reached
//! through a link the publisher distributes it under. [`ClientVersionFloors`]
//! is the per-platform minimum on its own, the phone counterpart of
//! [`BridgeVersionWindow`](crate::bridge::instance::BridgeVersionWindow): a
//! floor is a property of each platform, and a platform with none admits
//! every version.
//!
//! An app below its platform's floor learns it from the discovery document
//! alone: [`ClientVersionFloors::status`] answers [`WindowStatus::Below`]
//! for its reported version, and the app says so, links to the update and
//! blocks its own sign-in. The instance does not refuse sign-in or any other
//! route for an old app version: no route answers a version-specific status
//! (no `426`) and there is no error key for it, so a client never waits for
//! one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use crate::bridge::instance::WindowStatus;
use crate::devices::{AppIdentifier, DevicePlatform};
use crate::modules::ApiPaths;

pub const ANDROID_PACKAGE_CONTENT_TYPE: &str = "application/vnd.android.package-archive";

#[must_use]
pub const fn app_asset(platform: DevicePlatform) -> Option<&'static str> {
    match platform {
        DevicePlatform::Android => Some("android"),
        DevicePlatform::Ios
        | DevicePlatform::Windows
        | DevicePlatform::Macos
        | DevicePlatform::Linux
        | DevicePlatform::Unknown => None,
    }
}

// Why: the harness feed keys Linux by architecture (`linux-x86_64`,
// `linux-aarch64`) while the discovery document names one Linux app, so
// every Linux key reads as the one desktop platform.
#[must_use]
pub fn desktop_feed_platform(feed_platform: &str) -> Option<DevicePlatform> {
    let os = feed_platform
        .split_once('-')
        .map_or(feed_platform, |(os, _arch)| os);
    match os {
        "windows" => Some(DevicePlatform::Windows),
        "macos" => Some(DevicePlatform::Macos),
        "linux" => Some(DevicePlatform::Linux),
        _ => None,
    }
}

/// The `clients` section of the discovery document. A platform with no app
/// configured is absent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveryClients {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ios: Option<IosClient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android: Option<AndroidClient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<DesktopClient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos: Option<DesktopClient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<DesktopClient>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<AttachmentLimits>,
}

/// The instance's attachment limits, reported before upload and enforced by
/// the server on `POST` [`ApiPaths::UPLOADS`] whatever a client checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttachmentLimits {
    pub max_bytes: u64,
    pub allowed_types: Vec<String>,
}

impl AttachmentLimits {
    #[must_use]
    pub fn admits(&self, mime: &str, size: u64) -> bool {
        size <= self.max_bytes
            && self.allowed_types.iter().any(|allowed| {
                allowed
                    .strip_suffix("/*")
                    .map_or(allowed == mime, |family| {
                        mime.split_once('/').is_some_and(|(t, _)| t == family)
                    })
            })
    }
}

/// The iOS app of an instance and the link it is distributed under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IosClient {
    pub app_id: AppIdentifier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<semver::Version>,
    pub link: String,
}

/// The Android app of an instance and the path on the instance it downloads
/// from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AndroidClient {
    pub app_id: AppIdentifier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<semver::Version>,
    pub download_path: String,
}

impl AndroidClient {
    #[must_use]
    pub fn served_by_instance(app_id: AppIdentifier, min_version: Option<semver::Version>) -> Self {
        Self {
            app_id,
            min_version,
            download_path: ApiPaths::bridge_download(DevicePlatform::Android.as_str()),
        }
    }
}

/// A desktop app of an instance and the path on the instance it downloads
/// from.
///
/// The version and digest of the build on offer are the harness release
/// feed's (`GET /v1/harness/latest` for the same platform), not the
/// discovery document's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopClient {
    pub app_id: AppIdentifier,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_version: Option<semver::Version>,
    pub download_path: String,
}

impl DesktopClient {
    #[must_use]
    pub fn served_by_instance(
        platform: DevicePlatform,
        app_id: AppIdentifier,
        min_version: Option<semver::Version>,
    ) -> Option<Self> {
        match platform {
            DevicePlatform::Windows | DevicePlatform::Macos | DevicePlatform::Linux => Some(Self {
                app_id,
                min_version,
                download_path: ApiPaths::harness_download(platform.as_str()),
            }),
            DevicePlatform::Ios | DevicePlatform::Android | DevicePlatform::Unknown => None,
        }
    }
}

impl DiscoveryClients {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.ios.is_none()
            && self.android.is_none()
            && self.windows.is_none()
            && self.macos.is_none()
            && self.linux.is_none()
            && self.attachments.is_none()
    }

    #[must_use]
    pub const fn desktop(&self, platform: DevicePlatform) -> Option<&DesktopClient> {
        match platform {
            DevicePlatform::Windows => self.windows.as_ref(),
            DevicePlatform::Macos => self.macos.as_ref(),
            DevicePlatform::Linux => self.linux.as_ref(),
            DevicePlatform::Ios | DevicePlatform::Android | DevicePlatform::Unknown => None,
        }
    }

    #[must_use]
    pub fn version_floors(&self) -> ClientVersionFloors {
        ClientVersionFloors {
            ios: self.ios.as_ref().and_then(|c| c.min_version.clone()),
            android: self.android.as_ref().and_then(|c| c.min_version.clone()),
            windows: self.windows.as_ref().and_then(|c| c.min_version.clone()),
            macos: self.macos.as_ref().and_then(|c| c.min_version.clone()),
            linux: self.linux.as_ref().and_then(|c| c.min_version.clone()),
        }
    }
}

/// The oldest app version an instance admits on each app platform,
/// compared by strict semver precedence.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientVersionFloors {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ios: Option<semver::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub android: Option<semver::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<semver::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos: Option<semver::Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linux: Option<semver::Version>,
}

impl ClientVersionFloors {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.ios.is_none()
            && self.android.is_none()
            && self.windows.is_none()
            && self.macos.is_none()
            && self.linux.is_none()
    }

    #[must_use]
    pub const fn floor(&self, platform: DevicePlatform) -> Option<&semver::Version> {
        match platform {
            DevicePlatform::Ios => self.ios.as_ref(),
            DevicePlatform::Android => self.android.as_ref(),
            DevicePlatform::Windows => self.windows.as_ref(),
            DevicePlatform::Macos => self.macos.as_ref(),
            DevicePlatform::Linux => self.linux.as_ref(),
            DevicePlatform::Unknown => None,
        }
    }

    #[must_use]
    pub fn admits(&self, platform: DevicePlatform, version: &semver::Version) -> bool {
        self.floor(platform)
            .is_none_or(|min| version.cmp_precedence(min).is_ge())
    }

    #[must_use]
    pub fn status(&self, platform: DevicePlatform, reported: &str) -> WindowStatus {
        match semver::Version::parse(reported) {
            Err(_) => WindowStatus::Unknown,
            Ok(version) if self.admits(platform, &version) => WindowStatus::Within,
            Ok(_) => WindowStatus::Below,
        }
    }
}
