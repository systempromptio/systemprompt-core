//! Bridge self-update: ask the gateway what the newest build is, download it,
//! verify it, swap it in place.
//!
//! The gateway is the only update source. Release assets live in a private
//! GitHub repository, so the bridge cannot reach them directly — the gateway
//! holds the token and proxies, which also means staged rollouts and version
//! pinning are gateway-side config rather than a client release.
//!
//! Deliberately not behind the macOS/Windows `gui` gate: the `update` CLI
//! command is the only update path Linux has.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod automatic;
pub mod completion;
mod download;
mod error;
mod policy;
pub mod staged;
mod ui_state;

pub use download::download_verified;
pub use error::UpdateError;
pub use policy::{AutoUpdateDecision, auto_update_policy, automatic_enabled};
pub use staged::StagedUpdate;
pub use systemprompt_update::{DownloadProgress, UpdateStatus, platform_slug, swap};
pub use ui_state::UpdateUiState;

use systemprompt_update::UpdateTarget;
use systemprompt_update::install::{self, InstallStrategy};

use crate::release_version::is_newer;

use crate::gateway::GatewayClient;
use crate::gateway::types::ReleaseManifest;
use crate::ids::BearerToken;

pub fn target(client: &GatewayClient) -> Result<UpdateTarget, UpdateError> {
    let updates = crate::config::paths::bridge_update_dir().ok_or(UpdateError::NoUpdateDir)?;
    let brand = crate::brand::brand();
    UpdateTarget::bridge(
        brand.version,
        client.base_url_str(),
        updates,
        brand.binary_name,
    )
    .map_err(UpdateError::from)
}

pub async fn check(
    client: &GatewayClient,
    bearer: &BearerToken,
) -> Result<(UpdateStatus, ReleaseManifest), UpdateError> {
    let platform = platform_slug().ok_or(UpdateError::UnsupportedPlatform)?;
    let manifest = client.fetch_latest_release(bearer, platform).await?;
    let staged = staged::pending_for_running();
    let status = decide(
        crate::brand::brand().version,
        staged.as_ref().map(|s| s.version.as_str()),
        &manifest,
        &combined_window()?,
    )?;
    Ok((status, manifest))
}

pub async fn check_now(
    client: &GatewayClient,
    bearer: &BearerToken,
) -> Result<(UpdateStatus, ReleaseManifest), UpdateError> {
    let platform = platform_slug().ok_or(UpdateError::UnsupportedPlatform)?;
    let manifest = client.fetch_latest_release_fresh(bearer, platform).await?;
    let staged = staged::pending_for_running();
    let status = decide(
        crate::brand::brand().version,
        staged.as_ref().map(|s| s.version.as_str()),
        &manifest,
        &combined_window()?,
    )?;
    Ok((status, manifest))
}

fn combined_window() -> Result<crate::instance::window::CombinedWindow, UpdateError> {
    crate::instance::window::combined().map_err(|e| UpdateError::Window(Box::new(e)))
}

pub fn decide(
    local: &str,
    staged: Option<&str>,
    manifest: &ReleaseManifest,
    combined: &crate::instance::window::CombinedWindow,
) -> Result<UpdateStatus, UpdateError> {
    let remote = parse_remote(manifest)?;
    let staged = staged.filter(|staged| is_newer(staged, local));
    if staged == Some(manifest.version.as_str()) {
        crate::instance::window::admit_candidate(combined, &remote)?;
        return Ok(UpdateStatus::Staged {
            version: manifest.version.clone(),
        });
    }
    let local_version = parse_local(local)?;
    let ordering = remote.cmp_precedence(&local_version);
    if ordering.is_eq() && staged.is_some() {
        crate::instance::window::admit_candidate(combined, &remote)?;
        return Ok(UpdateStatus::Available {
            version: manifest.version.clone(),
            notes_url: manifest.notes_url.clone(),
        });
    }
    if ordering.is_eq() {
        return Ok(UpdateStatus::Current {
            version: local.to_owned(),
        });
    }
    let local_admitted = crate::instance::window::admit_candidate(combined, &local_version).is_ok();
    if ordering.is_lt() && local_admitted {
        return Ok(UpdateStatus::Current {
            version: local.to_owned(),
        });
    }
    crate::instance::window::admit_candidate(combined, &remote)?;
    Ok(UpdateStatus::Available {
        version: manifest.version.clone(),
        notes_url: manifest.notes_url.clone(),
    })
}

fn parse_remote(manifest: &ReleaseManifest) -> Result<semver::Version, UpdateError> {
    semver::Version::parse(&manifest.version).map_err(|source| UpdateError::BadRemoteVersion {
        version: manifest.version.clone(),
        source,
    })
}

fn parse_local(local: &str) -> Result<semver::Version, UpdateError> {
    semver::Version::parse(local).map_err(|source| UpdateError::BadLocalVersion {
        version: local.to_owned(),
        source,
    })
}

pub async fn apply(
    client: &GatewayClient,
    bearer: &BearerToken,
    manifest: &ReleaseManifest,
    on_progress: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<std::path::PathBuf, UpdateError> {
    let target = target(client)?;
    let marker = staged::marker_path().ok_or(UpdateError::NoUpdateDir)?;
    if staged::pending(&marker, crate::brand::brand().version)
        .is_some_and(|staged| staged.version == manifest.version)
    {
        tracing::info!(
            version = %manifest.version,
            "update: this release is already installed and waits for a restart"
        );
        return installed_path();
    }
    let dest = install::preflight(&target.install)?;
    let artifact =
        download_verified(client, bearer, &target.platform, manifest, on_progress).await?;
    let installed = install::replace(&target, &artifact, dest)?;
    if let Err(e) = std::fs::remove_file(&artifact) {
        tracing::debug!(error = %e, path = %artifact.display(), "update: staging cleanup failed");
    }
    install::program_file(&installed)
        .map_err(UpdateError::from)
        .and_then(|program| staged::record_installed(&marker, &manifest.version, &program))
        .map_err(|source| UpdateError::InstalledUnrecorded {
            version: manifest.version.clone(),
            installed: installed.clone(),
            source: Box::new(source),
        })?;
    Ok(installed)
}

pub fn preflight() -> Result<std::path::PathBuf, UpdateError> {
    install::preflight(&InstallStrategy::native()).map_err(UpdateError::from)
}

pub fn sweep_leftovers() {
    install::sweep_leftovers(&InstallStrategy::native());
}

pub fn installed_path() -> Result<std::path::PathBuf, UpdateError> {
    install::installed_path().map_err(UpdateError::from)
}

// Why: the successor holds off acquiring the single-instance lock and binding
// the proxy port until this process is gone. Without that wait it loses the
// race for both: it focuses a dying window instead of starting, and it binds a
// fallback port that every host profile written for the default rejects.
pub fn spawn_successor(installed: &std::path::Path) -> Result<(), UpdateError> {
    record_handoff();
    systemprompt_update::relaunch(installed).map_err(UpdateError::from)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn record_handoff() {
    crate::single_instance::record_handoff();
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
const fn record_handoff() {}
