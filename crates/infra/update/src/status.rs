//! Where the running build stands against the newest published one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::bridge::gateway::ReleaseManifest;

use crate::error::UpdateError;

/// The outcome of an update check.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UpdateStatus {
    Current {
        version: String,
    },
    Available {
        version: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        notes_url: Option<String>,
    },
    Staged {
        version: String,
    },
}

impl UpdateStatus {
    #[must_use]
    pub const fn is_available(&self) -> bool {
        matches!(*self, Self::Available { .. })
    }
}

#[must_use]
pub fn is_newer(candidate: &str, baseline: &str) -> bool {
    match (
        semver::Version::parse(candidate),
        semver::Version::parse(baseline),
    ) {
        (Ok(candidate), Ok(baseline)) => candidate.cmp_precedence(&baseline).is_gt(),
        _ => false,
    }
}

pub(crate) fn parse_remote(manifest: &ReleaseManifest) -> Result<semver::Version, UpdateError> {
    semver::Version::parse(&manifest.version).map_err(|source| UpdateError::BadRemoteVersion {
        version: manifest.version.clone(),
        source,
    })
}

pub(crate) fn parse_local(local: &str) -> Result<semver::Version, UpdateError> {
    semver::Version::parse(local).map_err(|source| UpdateError::BadLocalVersion {
        version: local.to_owned(),
        source,
    })
}

pub fn compare(
    local: &str,
    staged: Option<&str>,
    manifest: &ReleaseManifest,
) -> Result<UpdateStatus, UpdateError> {
    let remote = parse_remote(manifest)?;
    let local_version = parse_local(local)?;
    let staged = staged.filter(|staged| is_newer(staged, local));
    if staged == Some(manifest.version.as_str()) {
        return Ok(UpdateStatus::Staged {
            version: manifest.version.clone(),
        });
    }
    let ordering = remote.cmp_precedence(&local_version);
    if ordering.is_gt() || (ordering.is_eq() && staged.is_some()) {
        return Ok(UpdateStatus::Available {
            version: manifest.version.clone(),
            notes_url: manifest.notes_url.clone(),
        });
    }
    Ok(UpdateStatus::Current {
        version: local.to_owned(),
    })
}
