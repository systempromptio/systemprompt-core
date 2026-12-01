//! Updating the desktop app from the instance it signs in to.
//!
//! An instance that declares a desktop app (`clients.windows`, `macos` or
//! `linux` in its discovery document) serves the build through its release
//! feed under the platform's [`app_asset`] key: `GET /v1/bridge/latest`
//! names the version, size and SHA-256 of the build on offer, and
//! `GET /v1/bridge/download/{asset}` streams it, both to an anonymous caller
//! so an app below the floor can update before it signs in.
//!
//! [`SpClient::desktop_release`] reads the offer, [`SpClient::stage_update`]
//! downloads it into a directory the caller owns, refusing more bytes than
//! the offer names and any digest other than the offered one, and an
//! [`Installer`] hands the staged file to the platform. The digest is the
//! whole check: the release publishes no per-artifact signature a client
//! could verify, and the offer and the bytes travel over the same
//! instance origin.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod error;
mod install;

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha2::{Digest as _, Sha256};
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::clients::app_asset;
use systemprompt_models::bridge::gateway::ReleaseManifest;
use systemprompt_models::devices::DevicePlatform;
use tokio::io::AsyncWriteExt as _;

use crate::client::SpClient;
use crate::client::http::{DEFAULT_TIMEOUT, SMALL_BODY, decode, exchange, failure, transport};
use crate::protocol::names::hex;

pub use error::UpdateError;
pub use install::{Installer, NsisInstaller, UnsupportedInstaller, native_installer, nsis_script};

const LATEST_ENDPOINT: &str = "GET /v1/bridge/latest";
const DOWNLOAD_ENDPOINT: &str = "GET /v1/bridge/download/{platform}";
const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

/// The desktop build an instance offers for one platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopUpdate {
    pub platform: DevicePlatform,
    pub asset: &'static str,
    pub manifest: ReleaseManifest,
}

/// A downloaded build whose digest matched the offer, ready to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedUpdate {
    pub platform: DevicePlatform,
    pub version: String,
    pub path: PathBuf,
}

impl SpClient {
    pub async fn desktop_release(
        &self,
        platform: DevicePlatform,
    ) -> Result<DesktopUpdate, UpdateError> {
        let asset = desktop_asset(platform)?;
        let mut url = self.at(ApiPaths::BRIDGE_LATEST)?;
        url.query_pairs_mut().append_pair("platform", asset);
        let answer = exchange(LATEST_ENDPOINT, self.get(url), DEFAULT_TIMEOUT, SMALL_BODY).await?;
        if answer.status.as_u16() != 200 {
            return Err(failure(LATEST_ENDPOINT, &answer).into());
        }
        let manifest: ReleaseManifest = decode(LATEST_ENDPOINT, &answer)?;
        Ok(DesktopUpdate {
            platform,
            asset,
            manifest,
        })
    }

    pub async fn stage_update(
        &self,
        update: &DesktopUpdate,
        dir: &Path,
    ) -> Result<StagedUpdate, UpdateError> {
        let name = staged_name(update)?;
        tokio::fs::create_dir_all(dir)
            .await
            .map_err(|source| UpdateError::io(dir, source))?;
        let dest = dir.join(&name);
        let partial = dir.join(format!("{name}.partial"));
        let url = self.at(&ApiPaths::bridge_download(update.asset))?;
        let mut response = self
            .get_bytes(url)
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await
            .map_err(|error| transport(DOWNLOAD_ENDPOINT, error))?;
        if !response.status().is_success() {
            return Err(UpdateError::DownloadStatus {
                status: response.status().as_u16(),
            });
        }
        let mut out = tokio::fs::File::create(&partial)
            .await
            .map_err(|source| UpdateError::io(&partial, source))?;
        let mut hasher = Sha256::new();
        let mut received: u64 = 0;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| transport(DOWNLOAD_ENDPOINT, error))?
        {
            received = received.saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
            if received > update.manifest.size {
                discard(&partial).await;
                return Err(UpdateError::TooLarge {
                    expected: update.manifest.size,
                });
            }
            hasher.update(&chunk);
            out.write_all(&chunk)
                .await
                .map_err(|source| UpdateError::io(&partial, source))?;
        }
        out.flush()
            .await
            .map_err(|source| UpdateError::io(&partial, source))?;
        drop(out);
        if let Err(error) = check_digest(&update.manifest.sha256, &hasher.finalize()) {
            discard(&partial).await;
            return Err(error);
        }
        tokio::fs::rename(&partial, &dest)
            .await
            .map_err(|source| UpdateError::io(&dest, source))?;
        Ok(StagedUpdate {
            platform: update.platform,
            version: update.manifest.version.clone(),
            path: dest,
        })
    }
}

pub fn desktop_asset(platform: DevicePlatform) -> Result<&'static str, UpdateError> {
    match platform {
        DevicePlatform::Windows | DevicePlatform::Macos | DevicePlatform::Linux => {
            app_asset(platform).ok_or(UpdateError::NoDesktopApp { platform })
        },
        DevicePlatform::Ios | DevicePlatform::Android | DevicePlatform::Unknown => {
            Err(UpdateError::NoDesktopApp { platform })
        },
    }
}

pub fn check_digest(expected: &str, actual: &[u8]) -> Result<(), UpdateError> {
    let actual = hex(actual);
    if actual.eq_ignore_ascii_case(expected.trim()) {
        Ok(())
    } else {
        Err(UpdateError::DigestMismatch {
            expected: expected.to_owned(),
            actual,
        })
    }
}

pub fn staged_name(update: &DesktopUpdate) -> Result<String, UpdateError> {
    let version = &update.manifest.version;
    if version.is_empty()
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
    {
        return Err(UpdateError::UnsafeVersion {
            version: version.clone(),
        });
    }
    let extension = match update.platform {
        DevicePlatform::Windows => "exe",
        DevicePlatform::Macos => "zip",
        DevicePlatform::Linux
        | DevicePlatform::Ios
        | DevicePlatform::Android
        | DevicePlatform::Unknown => "tar.gz",
    };
    Ok(format!("{}-{version}.{extension}", update.asset))
}

async fn discard(path: &Path) {
    if let Err(error) = tokio::fs::remove_file(path).await {
        tracing::warn!(error = %error, path = %path.display(), "update: could not remove a refused download");
    }
}
