//! The agents list and attachment uploads.
//!
//! An upload is refused with 413 when its body is over the builder's
//! limit, naming the limit; otherwise it is held whole and answered as a
//! completed upload. No route constant names the upload's file name, so
//! every upload is named alike.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{SecondsFormat, TimeDelta, Utc};
use systemprompt_identifiers::DocumentUploadId;
use systemprompt_models::api::CollectionResponse;
use systemprompt_models::documents::client::DriveUpload;
use systemprompt_models::documents::content_hash;

use super::{refuse_as, session};
use crate::state::{InstanceState, lock};

const TOO_LARGE: &str = "upload_too_large";
const OCTET_STREAM: &str = "application/octet-stream";
const DEFAULT_NAME: &str = "attachment";
const COMPLETE: &str = "complete";

pub(crate) async fn agents(State(state): State<Arc<InstanceState>>, headers: HeaderMap) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let agents = lock(&state.mobile).agents.clone();
    Json(CollectionResponse::new(agents)).into_response()
}

pub(crate) async fn upload(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    if body.len() > state.upload_limit {
        return refuse_as(
            StatusCode::PAYLOAD_TOO_LARGE,
            Some(TOO_LARGE),
            &format!("an upload is at most {} bytes", state.upload_limit),
        );
    }
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let size = u64::try_from(body.len()).unwrap_or(u64::MAX);
    let upload = DriveUpload {
        upload_id: DocumentUploadId::generate(),
        name: DEFAULT_NAME.to_owned(),
        mime: header(CONTENT_TYPE.as_str()).unwrap_or_else(|| OCTET_STREAM.to_owned()),
        size,
        sha256: content_hash(&body).as_str().to_owned(),
        part_size: size,
        part_count: 1,
        status: COMPLETE.to_owned(),
        received_bytes: size,
        received_parts: vec![1],
        missing_parts: Vec::new(),
        blob_ref: None,
        expires_at: (Utc::now() + TimeDelta::hours(1)).to_rfc3339_opts(SecondsFormat::Secs, true),
    };
    lock(&state.mobile)
        .uploads
        .insert(upload.upload_id.clone(), (upload.clone(), body.to_vec()));
    (StatusCode::CREATED, Json(upload)).into_response()
}
