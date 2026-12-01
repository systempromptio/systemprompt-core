//! A desktop app served from the instance's own disk: the one installer
//! file in the platform's `artifact_dir`, offered as its configured
//! version with the digest of the bytes on disk.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};
use systemprompt_models::bridge::gateway::ReleaseManifest;

use super::error::ReleaseError;

/// The installer file of one platform and the bytes it holds.
#[derive(Debug)]
pub(super) struct LocalArtifact {
    pub(super) name: String,
    pub(super) bytes: Vec<u8>,
    pub(super) manifest: ReleaseManifest,
}

pub(super) async fn read(
    dir: &str,
    version: &semver::Version,
) -> Result<LocalArtifact, ReleaseError> {
    let path = only_file(Path::new(dir)).await?;
    let bytes = tokio::fs::read(&path).await.map_err(|source| {
        tracing::warn!(error = %source, path = %path.display(), "desktop app artifact unreadable");
        ReleaseError::Unavailable
    })?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let manifest = ReleaseManifest {
        version: version.to_string(),
        sha256: hex::encode(Sha256::digest(&bytes)),
        size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        notes_url: None,
    };
    Ok(LocalArtifact {
        name,
        bytes,
        manifest,
    })
}

async fn only_file(dir: &Path) -> Result<PathBuf, ReleaseError> {
    let unavailable = |why: &str| {
        tracing::warn!(dir = %dir.display(), why, "desktop app artifact directory serves nothing");
        ReleaseError::Unavailable
    };
    let mut entries = tokio::fs::read_dir(dir)
        .await
        .map_err(|_unreadable| unavailable("unreadable"))?;
    let mut files = Vec::new();
    while let Some(entry) = entries
        .next_entry()
        .await
        .map_err(|_unreadable| unavailable("unreadable"))?
    {
        if entry.file_type().await.is_ok_and(|kind| kind.is_file()) {
            files.push(entry.path());
        }
    }
    match <[PathBuf; 1]>::try_from(files) {
        Ok([file]) => Ok(file),
        Err(_) => Err(unavailable("expected exactly one installer file")),
    }
}
