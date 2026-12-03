//! The `copy_extension_assets` job from a member's side: two members each
//! declare an asset with `Contributions::asset_with`, the composition admits
//! them, and the generator's job copies both into the web dist from the
//! kernel's `AdmittedAssets`, with no member naming the other. A missing
//! required asset fails the job; `copy_admitted_assets` is the same step for
//! a publish pipeline.

use std::sync::Arc;

use systemprompt_config::paths::AppPaths;
use systemprompt_extension::{
    AdmittedAssets, AssetDefinition, AssetPaths, ContributionError, Contributions, Extension,
    ExtensionMetadata,
};
use systemprompt_generator::{
    COPY_EXTENSION_ASSETS_JOB, CopyExtensionAssetsJob, copy_admitted_assets,
};
use systemprompt_identifiers::Actor;
use systemprompt_manifest::profile::PathsConfig;
use systemprompt_provider_contracts::{Dependencies, Job, JobContext, JobScope};
use systemprompt_test_fixtures::{fixture_admitted_of, unique_user_id};
use tempfile::TempDir;

struct DeclaresAsset {
    id: &'static str,
    source: &'static str,
    destination: &'static str,
}

impl Extension for DeclaresAsset {
    fn metadata(&self) -> ExtensionMetadata {
        ExtensionMetadata {
            id: self.id,
            name: "Asset probe",
            version: "0.0.0",
        }
    }

    fn contribute(&self, c: &mut Contributions<'_>) -> Result<(), ContributionError> {
        let (source, destination) = (self.source, self.destination);
        c.asset_with(move |paths: &dyn AssetPaths| {
            vec![AssetDefinition::css(
                paths.storage_files().join(source),
                destination,
            )]
        });
        Ok(())
    }
}

fn make_app_paths(tmp: &TempDir) -> AppPaths {
    let p = tmp.path().to_string_lossy().to_string();
    AppPaths::from_profile(
        &PathsConfig {
            root: None,
            system: p.clone(),
            services: p.clone(),
            bin: p.clone(),
            web_path: Some(p.clone()),
            storage: Some(p),
            geoip_database: None,
            shipped_files: None,
            data: None,
        },
        systemprompt_manifest::PathResolution::Canonicalize,
        None,
    )
    .expect("paths")
}

fn two_members() -> AdmittedAssets {
    let admitted = fixture_admitted_of(vec![
        Box::new(DeclaresAsset {
            id: "asset-probe-site",
            source: "asset-probe/site.css",
            destination: "css/asset-probe-site.css",
        }),
        Box::new(DeclaresAsset {
            id: "asset-probe-console",
            source: "asset-probe/console.css",
            destination: "css/asset-probe-console.css",
        }),
    ]);
    AdmittedAssets::of(admitted.built())
}

fn write_source(paths: &AppPaths, relative: &str) {
    let source = paths.storage_files().join(relative);
    std::fs::create_dir_all(source.parent().expect("parent")).expect("mkdir source");
    std::fs::write(source, relative).expect("write source");
}

fn job_context(paths: AppPaths, assets: AdmittedAssets) -> JobContext {
    JobContext::new(
        Actor::user(unique_user_id("copy-assets-member")),
        Dependencies::new().with(Arc::new(paths)).with(assets),
    )
}

#[test]
fn the_job_is_the_node_scoped_copy_extension_assets_job() {
    assert_eq!(CopyExtensionAssetsJob.name(), COPY_EXTENSION_ASSETS_JOB);
    assert_eq!(COPY_EXTENSION_ASSETS_JOB, "copy_extension_assets");
    assert_eq!(CopyExtensionAssetsJob.scope(), JobScope::Node);
    assert_eq!(CopyExtensionAssetsJob.requires().len(), 2);
}

#[tokio::test]
async fn every_admitted_members_declared_asset_is_copied() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = make_app_paths(&tmp);
    write_source(&paths, "asset-probe/site.css");
    write_source(&paths, "asset-probe/console.css");
    let dist = paths.web_dist().to_path_buf();

    let result = CopyExtensionAssetsJob
        .execute(&job_context(paths, two_members()))
        .await
        .expect("the job copies");

    assert!(result.success);
    assert_eq!(
        std::fs::read_to_string(dist.join("css/asset-probe-site.css")).expect("site asset"),
        "asset-probe/site.css"
    );
    assert_eq!(
        std::fs::read_to_string(dist.join("css/asset-probe-console.css")).expect("console asset"),
        "asset-probe/console.css"
    );
}

#[tokio::test]
async fn a_missing_required_asset_fails_the_job() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = make_app_paths(&tmp);
    write_source(&paths, "asset-probe/site.css");

    CopyExtensionAssetsJob
        .execute(&job_context(paths, two_members()))
        .await
        .expect_err("the console member's required asset is missing");
}

#[tokio::test]
async fn a_publish_step_copies_the_admitted_assets_directly() {
    let tmp = TempDir::new().expect("tempdir");
    let paths = make_app_paths(&tmp);
    write_source(&paths, "asset-probe/site.css");
    write_source(&paths, "asset-probe/console.css");

    let result = copy_admitted_assets(&paths, &two_members())
        .await
        .expect("the publish step copies");
    assert_eq!(result.items_processed, Some(2));
    assert!(paths.web_dist().join("css/asset-probe-site.css").is_file());
}

#[tokio::test]
async fn without_admitted_assets_in_the_context_the_job_names_the_missing_view() {
    let tmp = TempDir::new().expect("tempdir");
    let ctx = JobContext::new(
        Actor::user(unique_user_id("copy-assets-member")),
        Dependencies::new().with(Arc::new(make_app_paths(&tmp))),
    );
    let err = CopyExtensionAssetsJob
        .execute(&ctx)
        .await
        .expect_err("no admitted assets");
    assert!(
        matches!(err, systemprompt_provider_contracts::ProviderError::MissingDependency(ref m) if m.type_name().contains("AdmittedAssets")),
        "unexpected error: {err:?}"
    );
}
