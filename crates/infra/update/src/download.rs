//! Streaming artifact download with mandatory size and digest verification.
//!
//! Bytes are written to a temporary sibling of the destination and hashed as
//! they arrive. The file takes its final name only when the byte count and the
//! SHA-256 both match the manifest; a mismatch, a cancel or a failed read
//! removes the temporary file, so no partial download is ever accepted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt as _;
use sha2::{Digest as _, Sha256};
use systemprompt_models::bridge::gateway::ReleaseManifest;

use crate::auth::FeedAuth;
use crate::error::UpdateError;
use crate::fsutil::{hex_encode, remove_leftover_file, temp_path_for};
use crate::progress::{Cancel, DownloadProgress};
use crate::target::UpdateTarget;

const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

pub async fn download_verified(
    http: &reqwest::Client,
    target: &UpdateTarget,
    auth: &dyn FeedAuth,
    manifest: &ReleaseManifest,
    cancel: &Cancel,
    on_progress: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<PathBuf, UpdateError> {
    let request = http.get(target.download_url()).timeout(DOWNLOAD_TIMEOUT);
    let resp = auth
        .authorize(request)
        .send()
        .await
        .map_err(|e| UpdateError::Download(Box::new(e)))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(UpdateError::DownloadStatus { status });
    }
    stream_verified(
        resp,
        &target.artifact_path(&manifest.version),
        manifest,
        cancel,
        on_progress,
    )
    .await
}

pub async fn stream_verified(
    resp: reqwest::Response,
    dest: &Path,
    manifest: &ReleaseManifest,
    cancel: &Cancel,
    on_progress: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<PathBuf, UpdateError> {
    let dir = dest.parent().ok_or(UpdateError::NoUpdateDir)?;
    std::fs::create_dir_all(dir).map_err(|e| UpdateError::io(dir, e))?;
    let tmp = temp_path_for(dest);

    let streamed = stream_to_file(resp, &tmp, manifest.size, cancel, on_progress).await;
    let verified = streamed.and_then(|(digest, received)| verify(manifest, &digest, received));
    if let Err(e) = verified {
        remove_leftover_file(&tmp);
        return Err(e);
    }

    std::fs::rename(&tmp, dest).map_err(|e| {
        remove_leftover_file(&tmp);
        UpdateError::io(dest, e)
    })?;
    prune_superseded(dir, dest);
    tracing::info!(
        version = %manifest.version,
        path = %dest.display(),
        "update: artifact downloaded and verified"
    );
    Ok(dest.to_path_buf())
}

fn verify(manifest: &ReleaseManifest, digest: &[u8; 32], received: u64) -> Result<(), UpdateError> {
    if received != manifest.size {
        return Err(UpdateError::SizeMismatch {
            expected: manifest.size,
            actual: received,
        });
    }
    let actual = hex_encode(digest);
    if !actual.eq_ignore_ascii_case(&manifest.sha256) {
        return Err(UpdateError::ChecksumMismatch {
            expected: manifest.sha256.clone(),
            actual,
        });
    }
    Ok(())
}

fn prune_superseded(updates: &Path, keep: &Path) {
    let entries = match std::fs::read_dir(updates) {
        Ok(entries) => entries,
        Err(e) => {
            tracing::warn!(error = %e, path = %updates.display(), "update: could not list superseded downloads");
            return;
        },
    };
    for path in entries.filter_map(|entry| entry.ok().map(|entry| entry.path())) {
        if path == keep || !path.is_file() {
            continue;
        }
        if let Err(e) = std::fs::remove_file(&path) {
            tracing::warn!(error = %e, path = %path.display(), "update: could not remove superseded download");
        }
    }
}

async fn stream_to_file(
    resp: reqwest::Response,
    tmp: &Path,
    total: u64,
    cancel: &Cancel,
    on_progress: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<([u8; 32], u64), UpdateError> {
    let mut file = std::fs::File::create(tmp).map_err(|e| UpdateError::io(tmp, e))?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        if cancel.is_cancelled() {
            return Err(UpdateError::Cancelled);
        }
        let chunk = chunk.map_err(|e| UpdateError::Download(Box::new(e)))?;
        received = received.saturating_add(chunk.len() as u64);
        if received > total {
            return Err(UpdateError::SizeMismatch {
                expected: total,
                actual: received,
            });
        }
        hasher.update(&chunk);
        file.write_all(&chunk).map_err(|e| UpdateError::io(tmp, e))?;
        on_progress(DownloadProgress { received, total });
    }
    if cancel.is_cancelled() {
        return Err(UpdateError::Cancelled);
    }
    file.flush().map_err(|e| UpdateError::io(tmp, e))?;
    file.sync_all().map_err(|e| UpdateError::io(tmp, e))?;

    Ok((hasher.finalize().into(), received))
}
