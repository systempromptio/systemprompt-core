//! The release feeds and their download routes: the Android app on the
//! bridge's, and the desktop harness on its own.
//!
//! As core serves the Android app to a phone that has no app yet, both bridge
//! routes answer without a credential. `GET` on the latest route names the
//! scripted package's version, SHA-256 and size; the download route serves its
//! bytes as an Android package. A platform with no scripted package answers
//! 404.
//!
//! The harness routes serve one scripted release for every platform and
//! channel, as core serves the harness only to a credential it issued: a
//! session token or the personal access token, else 401. The latest route
//! names the release's version, the SHA-256 and size of its artifact and its
//! notes; the download route serves the artifact's bytes. With no scripted
//! release both answer 404.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use systemprompt_models::bridge::clients::ANDROID_PACKAGE_CONTENT_TYPE;
use systemprompt_models::bridge::gateway::ReleaseManifest;
use systemprompt_models::devices::DevicePlatform;
use systemprompt_models::documents::content_hash;

use super::{holds_model_credential, refuse, unauthorized};
use crate::mobile::AndroidPackage;
use crate::state::InstanceState;

const PACKAGE_NAME: &str = "app.apk";
const ARTIFACT_CONTENT_TYPE: &str = "application/octet-stream";

/// The harness release the harness feed serves: its version, the artifact's
/// bytes and the release notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessRelease {
    pub version: String,
    pub bytes: Vec<u8>,
    pub notes: Option<String>,
}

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

fn manifest(version: &str, bytes: &[u8], notes: Option<String>) -> ReleaseManifest {
    ReleaseManifest {
        version: version.to_owned(),
        sha256: content_hash(bytes).as_str().to_owned(),
        size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
        notes_url: None,
        notes,
        rollout: None,
    }
}

fn attachment(content_type: &str, name: &str, bytes: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type.to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        bytes,
    )
        .into_response()
}

pub(crate) async fn latest(
    State(state): State<Arc<InstanceState>>,
    Query(query): Query<LatestQuery>,
) -> Response {
    match package(&state, &query.platform) {
        Ok(package) => Json(manifest(&package.version, &package.bytes, None)).into_response(),
        Err(refused) => refused,
    }
}

pub(crate) async fn download(
    State(state): State<Arc<InstanceState>>,
    Path(platform): Path<String>,
) -> Response {
    match package(&state, &platform) {
        Ok(package) => attachment(
            ANDROID_PACKAGE_CONTENT_TYPE,
            PACKAGE_NAME,
            package.bytes.clone(),
        ),
        Err(refused) => refused,
    }
}

fn harness_release<'a>(
    state: &'a InstanceState,
    headers: &HeaderMap,
) -> Result<&'a HarnessRelease, Response> {
    if !holds_model_credential(state, headers) {
        return Err(unauthorized(
            "a credential this instance issued is required",
        ));
    }
    state.harness_release.as_ref().ok_or_else(|| {
        refuse(
            StatusCode::NOT_FOUND,
            "the scripted instance serves no harness release",
        )
    })
}

pub(crate) async fn harness_latest(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    match harness_release(&state, &headers) {
        Ok(release) => Json(manifest(
            &release.version,
            &release.bytes,
            release.notes.clone(),
        ))
        .into_response(),
        Err(refused) => refused,
    }
}

pub(crate) async fn harness_download(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path(_platform): Path<String>,
) -> Response {
    match harness_release(&state, &headers) {
        Ok(release) => attachment(
            ARTIFACT_CONTENT_TYPE,
            &format!("harness-{}", release.version),
            release.bytes.clone(),
        ),
        Err(refused) => refused,
    }
}
