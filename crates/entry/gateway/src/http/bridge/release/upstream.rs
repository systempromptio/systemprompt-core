//! Construction helpers the release feed shares: the timed HTTP client, the
//! server's own version ceiling, the configured-platform check, the media
//! type a platform's asset is served under and the release notes a manifest
//! carries, cut to [`NOTES_LIMIT`] bytes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_manifest::services::BridgeReleasesSpec;
use systemprompt_models::devices::DevicePlatform;
use systemprompt_models::net::{HTTP_CONNECT_TIMEOUT, HTTP_DEFAULT_TIMEOUT};

use systemprompt_models::bridge::clients::ANDROID_PACKAGE_CONTENT_TYPE;
use systemprompt_models::bridge::gateway::ReleaseManifest;
use systemprompt_models::bridge::rollout::ReleaseRollout;

use super::error::ReleaseError;

const BINARY_CONTENT_TYPE: &str = "application/octet-stream";

pub const NOTES_LIMIT: usize = 16 * 1024;

#[must_use]
pub fn asset_content_type(platform: &str) -> &'static str {
    if platform == DevicePlatform::Android.as_str() {
        ANDROID_PACKAGE_CONTENT_TYPE
    } else {
        BINARY_CONTENT_TYPE
    }
}

/// One platform's release as the feed resolved it: what `/latest` answers with
/// plus the asset `/download` streams.
#[derive(Debug, Clone)]
pub struct ResolvedRelease {
    pub manifest: ReleaseManifest,
    pub asset: ResolvedAsset,
}

/// Where a platform's asset lives, without the digest.
///
/// Separate because `/download` proxies bytes and never needs `SHA256SUMS`;
/// making it wait on that fetch would turn a missing checksum file into a
/// failed download of a binary that is right there.
#[derive(Debug, Clone)]
pub struct ResolvedAsset {
    pub version: String,
    pub size: u64,
    pub notes_url: Option<String>,
    pub notes: Option<String>,
    pub rollout: Option<ReleaseRollout>,
    pub name: String,
    pub url: String,
    pub(super) sums_url: Option<String>,
}

#[must_use]
pub fn release_notes(body: Option<&str>) -> Option<String> {
    let body = body?.trim();
    if body.is_empty() {
        return None;
    }
    if body.len() <= NOTES_LIMIT {
        return Some(body.to_owned());
    }
    let mut end = NOTES_LIMIT;
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    Some(body[..end].trim_end().to_owned())
}

pub(super) fn cache_key(platform: &str, channel: Option<&str>) -> String {
    channel.map_or_else(|| platform.to_owned(), |name| format!("{platform}@{name}"))
}

fn pkg_component(digits: &str) -> u64 {
    digits.parse().unwrap_or(0)
}

pub(super) fn server_version() -> semver::Version {
    semver::Version::new(
        pkg_component(env!("CARGO_PKG_VERSION_MAJOR")),
        pkg_component(env!("CARGO_PKG_VERSION_MINOR")),
        pkg_component(env!("CARGO_PKG_VERSION_PATCH")),
    )
}

pub(super) fn http_client() -> Result<reqwest::Client, ReleaseError> {
    reqwest::Client::builder()
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .read_timeout(HTTP_DEFAULT_TIMEOUT)
        .build()
        .map_err(|source| ReleaseError::Request {
            stage: "http client build",
            source,
        })
}

pub(super) fn known_platform<'a>(
    spec: &'a BridgeReleasesSpec,
    platform: &str,
) -> Result<&'a String, ReleaseError> {
    spec.assets
        .get(platform)
        .ok_or_else(|| ReleaseError::UnknownPlatform {
            platform: platform.to_owned(),
        })
}
