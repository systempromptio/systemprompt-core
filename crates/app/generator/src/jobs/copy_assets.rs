//! Implementation of the `copy_extension_assets` step: [`declared_assets`]
//! evaluates every admitted member's asset declarations against the
//! application paths, [`execute_copy_extension_assets`] copies them into
//! the build output directory, and [`copy_admitted_assets`] does both over the
//! kernel's `AdmittedAssets`, for a publish step or the job. A missing required asset fails the step; a
//! missing optional one is counted and logged.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;
use systemprompt_config::paths::AppPaths;
use systemprompt_extension::{AdmittedAssets, AssetDefinition, AssetPaths, BuiltState};
use systemprompt_identifiers::ExtensionId;
use systemprompt_traits::JobResult;

use crate::error::{GeneratorResult as Result, PublishError};

#[must_use]
pub fn declared_assets(
    built: &BuiltState,
    paths: &dyn AssetPaths,
) -> Vec<(ExtensionId, AssetDefinition)> {
    built
        .members()
        .flat_map(|member| {
            member
                .sink
                .assets()
                .iter()
                .flat_map(|declare| declare(paths))
                .map(move |asset| (member.owner.clone(), asset))
        })
        .collect()
}

pub async fn copy_admitted_assets(
    paths: &AppPaths,
    assets: &AdmittedAssets,
) -> Result<JobResult> {
    execute_copy_extension_assets(paths, &assets.required(paths)).await
}

pub async fn execute_copy_extension_assets(
    paths: &AppPaths,
    assets: &[(ExtensionId, AssetDefinition)],
) -> Result<JobResult> {
    let start_time = std::time::Instant::now();

    tracing::info!("Copy extension assets job started");

    if assets.is_empty() {
        let duration_ms = start_time.elapsed().as_millis() as u64;
        tracing::info!(duration_ms, "No extension assets to copy");
        return Ok(JobResult::success()
            .with_stats(0, 0)
            .with_duration(duration_ms));
    }

    let dist_dir = paths.web().dist();

    let mut copied = 0u64;
    let mut failed = 0u64;

    for (ext_id, asset) in assets {
        match copy_asset(dist_dir, ext_id, asset).await {
            Ok(()) => copied += 1,
            Err(e) => {
                if asset.is_required() {
                    return Err(e);
                }
                tracing::warn!(
                    extension = %ext_id,
                    asset = %asset.source().display(),
                    error = %e,
                    "Optional asset copy failed"
                );
                failed += 1;
            },
        }
    }

    let duration_ms = start_time.elapsed().as_millis() as u64;

    tracing::info!(
        copied,
        failed,
        duration_ms,
        "Copy extension assets job completed"
    );

    Ok(JobResult::success()
        .with_stats(copied, failed)
        .with_duration(duration_ms))
}

pub async fn copy_asset(
    dist_dir: &Path,
    ext_id: &ExtensionId,
    asset: &AssetDefinition,
) -> Result<()> {
    let dest_path = dist_dir.join(asset.destination());

    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| {
            PublishError::io_context(
                format!("Failed to create directory {}", parent.display()),
                e,
            )
        })?;
    }

    crate::atomic::copy_atomic(asset.source(), &dest_path)
        .await
        .map_err(|e| {
            PublishError::io_context(
                format!(
                    "Failed to copy asset from {} to {}",
                    asset.source().display(),
                    dest_path.display()
                ),
                e,
            )
        })?;

    tracing::debug!(
        extension = %ext_id,
        source = %asset.source().display(),
        destination = %dest_path.display(),
        "Copied extension asset"
    );

    Ok(())
}
