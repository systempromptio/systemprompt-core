//! [`CopyExtensionAssetsJob`]: the `copy_extension_assets` job the generator
//! member contributes. It copies every admitted member's declared assets
//! (`AdmittedAssets`, which the kernel seeds open) into the web dist, so a
//! member declares an asset once with `Contributions::assets` and no member
//! copies another's.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use async_trait::async_trait;
use std::sync::Arc;

use systemprompt_config::paths::AppPaths;
use systemprompt_extension::AdmittedAssets;
use systemprompt_provider_contracts::{
    Job, JobContext, JobResult, JobScope, ProviderError, ProviderResult, StateRequirement,
};

use super::copy_assets::copy_admitted_assets;

pub const COPY_EXTENSION_ASSETS_JOB: &str = "copy_extension_assets";

#[derive(Debug, Clone, Copy)]
pub struct CopyExtensionAssetsJob;

#[async_trait]
impl Job for CopyExtensionAssetsJob {
    fn name(&self) -> &'static str {
        COPY_EXTENSION_ASSETS_JOB
    }

    fn description(&self) -> &'static str {
        "Copies every admitted member's declared assets into the web dist directory"
    }

    fn schedule(&self) -> &'static str {
        "0 */15 * * * *"
    }

    fn scope(&self) -> JobScope {
        JobScope::Node
    }

    fn requires(&self) -> Vec<StateRequirement> {
        vec![
            StateRequirement::of::<Arc<AppPaths>>(),
            StateRequirement::of::<AdmittedAssets>(),
        ]
    }

    async fn execute(&self, ctx: &JobContext) -> ProviderResult<JobResult> {
        let paths = ctx.get::<Arc<AppPaths>>()?;
        let assets = ctx.get::<AdmittedAssets>()?;
        copy_admitted_assets(paths, assets)
            .await
            .map_err(|e| ProviderError::Internal(Box::new(e)))
    }
}
