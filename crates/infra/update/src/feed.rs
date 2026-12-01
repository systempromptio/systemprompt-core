//! Asking the feed for the newest build of the target's platform.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::auth::FeedAuth;
use crate::error::UpdateError;
use crate::status::{UpdateStatus, compare};
use crate::target::UpdateTarget;
use systemprompt_models::bridge::gateway::ReleaseManifest;

pub async fn fetch_manifest(
    http: &reqwest::Client,
    target: &UpdateTarget,
    auth: &dyn FeedAuth,
    fresh: bool,
) -> Result<ReleaseManifest, UpdateError> {
    let request = http
        .get(target.latest_url(fresh))
        .header(reqwest::header::CACHE_CONTROL, "no-cache");
    let resp = auth
        .authorize(request)
        .send()
        .await
        .map_err(|e| UpdateError::Feed(Box::new(e)))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(UpdateError::FeedStatus { status });
    }
    resp.json::<ReleaseManifest>()
        .await
        .map_err(|e| UpdateError::FeedDecode(Box::new(e)))
}

pub async fn check(
    http: &reqwest::Client,
    target: &UpdateTarget,
    auth: &dyn FeedAuth,
    staged: Option<&str>,
    fresh: bool,
) -> Result<(UpdateStatus, ReleaseManifest), UpdateError> {
    let manifest = fetch_manifest(http, target, auth, fresh).await?;
    let status = compare(&target.version, staged, &manifest)?;
    Ok((status, manifest))
}
