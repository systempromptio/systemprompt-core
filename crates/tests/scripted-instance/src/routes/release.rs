//! The release feed and the download route, for the Android app alone.
//!
//! As core serves them to a phone that has no app yet, both answer without
//! a credential. `GET` on the latest route names the scripted package's
//! version, SHA-256 and size; the download route serves its bytes as an
//! Android package. A platform with no scripted package answers 404.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use systemprompt_models::bridge::gateway::ReleaseManifest;
use systemprompt_models::devices::DevicePlatform;
use systemprompt_models::documents::content_hash;

use super::refuse;
use crate::mobile::AndroidPackage;
use crate::state::InstanceState;

const ANDROID_PACKAGE_CONTENT_TYPE: &str = "application/vnd.android.package-archive";
const PACKAGE_NAME: &str = "app.apk";

#[derive(Debug, Deserialize)]
pub(crate) struct LatestQuery {
    platform: String,
}

fn package<'a>(state: &'a InstanceState, platform: &str) -> Result<&'a AndroidPackage, Response> {
    state
        .android_package
        .as_ref()
        .filter(|_held| platform == DevicePlatform::Android.as_str())
        .ok_or_else(|| {
            refuse(
                StatusCode::NOT_FOUND,
                "the scripted instance serves no package for this platform",
            )
        })
}

fn manifest(package: &AndroidPackage) -> ReleaseManifest {
    ReleaseManifest {
        version: package.version.clone(),
        sha256: content_hash(&package.bytes).as_str().to_owned(),
        size: u64::try_from(package.bytes.len()).unwrap_or(u64::MAX),
        notes_url: None,
    }
}

pub(crate) async fn latest(
    State(state): State<Arc<InstanceState>>,
    Query(query): Query<LatestQuery>,
) -> Response {
    match package(&state, &query.platform) {
        Ok(package) => Json(manifest(package)).into_response(),
        Err(refused) => refused,
    }
}

pub(crate) async fn download(
    State(state): State<Arc<InstanceState>>,
    Path(platform): Path<String>,
) -> Response {
    match package(&state, &platform) {
        Ok(package) => (
            StatusCode::OK,
            [
                (
                    header::CONTENT_TYPE,
                    ANDROID_PACKAGE_CONTENT_TYPE.to_owned(),
                ),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{PACKAGE_NAME}\""),
                ),
            ],
            package.bytes.clone(),
        )
            .into_response(),
        Err(refused) => refused,
    }
}
