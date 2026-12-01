//! Fetching a release artifact from the gateway. Streaming, size and digest
//! verification and pruning are the update slice's; the bridge owns the
//! request, so a refusal reads as the gateway's own rejection.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::time::Duration;

use systemprompt_update::{Cancel, DownloadProgress, stream_verified};

use crate::gateway::GatewayClient;
use crate::gateway::types::ReleaseManifest;
use crate::ids::BearerToken;
use crate::update::error::UpdateError;

const DOWNLOAD_TIMEOUT: Duration = Duration::from_mins(15);

pub async fn download_verified(
    client: &GatewayClient,
    bearer: &BearerToken,
    platform: &str,
    manifest: &ReleaseManifest,
    on_progress: &(dyn Fn(DownloadProgress) + Send + Sync),
) -> Result<PathBuf, UpdateError> {
    let updates = crate::config::paths::bridge_update_dir().ok_or(UpdateError::NoUpdateDir)?;
    let dest = updates.join(format!("update-{}-{}", manifest.version, platform));

    let url = client.url(&systemprompt_models::ApiPaths::bridge_download(platform));
    let resp = client
        .http()
        .get(&url)
        .bearer_auth(bearer.expose())
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await
        .map_err(|e| UpdateError::Download(Box::new(e)))?;
    if !resp.status().is_success() {
        let (status, rejection) = crate::gateway::GatewayRejection::read(resp).await;
        return Err(UpdateError::DownloadStatus { status, rejection });
    }

    stream_verified(resp, &dest, manifest, &Cancel::new(), on_progress)
        .await
        .map_err(UpdateError::from)
}
