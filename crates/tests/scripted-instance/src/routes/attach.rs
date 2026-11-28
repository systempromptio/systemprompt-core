//! The agents list and opening an attachment upload.
//!
//! `POST` on the uploads route reads an `OpenUploadRequest` and checks it
//! against the attachment limits the discovery document reports: with none
//! the instance accepts no attachment; a size over `max_bytes` is refused
//! with 413 and a type the limits do not admit with 415, each before any
//! byte is sent. An accepted upload is held open with every part missing.
//!
//! A part is stored when its number is in the upload and its body is the
//! length that part covers, and answers its size and SHA-256; a part sent
//! again replaces the earlier one. Completion is refused with 409 while a
//! part is missing and with 422 when the joined parts do not hash to the
//! declared SHA-256; otherwise it answers the blob, its ref that hash.

use std::sync::Arc;

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{SecondsFormat, TimeDelta, Utc};
use systemprompt_identifiers::DocumentUploadId;
use systemprompt_models::api::CollectionResponse;
use systemprompt_models::documents::client::{
    DriveBlob, DriveUpload, DriveUploadPart, INLINE_UPLOAD_LIMIT, OpenUploadRequest,
};
use systemprompt_models::documents::content_hash;

use super::{refuse_as, session};
use crate::state::{InstanceState, lock};

const NO_ATTACHMENTS: &str = "attachments_disabled";
const TOO_LARGE: &str = "upload_too_large";
const UNSUPPORTED: &str = "unsupported_attachment_type";
const OPEN: &str = "open";
const COMPLETED: &str = "completed";
const NO_UPLOAD: &str = "upload_not_found";
const BAD_PART: &str = "upload_part_invalid";
const NOT_OPEN: &str = "upload_not_open";
const INCOMPLETE: &str = "upload_incomplete";
const HASH_MISMATCH: &str = "upload_hash_mismatch";

pub(crate) async fn agents(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let agents = lock(&state.mobile).agents.clone();
    Json(CollectionResponse::new(agents)).into_response()
}

pub(crate) async fn open(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<OpenUploadRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let Some(limits) = state.clients.attachments.as_ref() else {
        return refuse_as(
            StatusCode::FORBIDDEN,
            Some(NO_ATTACHMENTS),
            "the instance accepts no attachments",
        );
    };
    if request.size > limits.max_bytes {
        return refuse_as(
            StatusCode::PAYLOAD_TOO_LARGE,
            Some(TOO_LARGE),
            &format!("an attachment is at most {} bytes", limits.max_bytes),
        );
    }
    if !limits.admits(&request.mime, request.size) {
        return refuse_as(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Some(UNSUPPORTED),
            &format!(
                "the instance accepts no attachment of type {:?}",
                request.mime
            ),
        );
    }
    let part_size = u64::try_from(INLINE_UPLOAD_LIMIT).unwrap_or(u64::MAX);
    let part_count = u32::try_from(request.size.div_ceil(part_size).max(1)).unwrap_or(u32::MAX);
    let upload = DriveUpload {
        upload_id: DocumentUploadId::generate(),
        name: request.name,
        mime: request.mime,
        size: request.size,
        sha256: request.sha256,
        part_size,
        part_count,
        status: OPEN.to_owned(),
        received_bytes: 0,
        received_parts: Vec::new(),
        missing_parts: (1..=part_count).collect(),
        blob_ref: None,
        expires_at: (Utc::now() + TimeDelta::hours(1)).to_rfc3339_opts(SecondsFormat::Secs, true),
    };
    lock(&state.mobile)
        .uploads
        .insert(upload.upload_id.clone(), upload.clone());
    (StatusCode::CREATED, Json(upload)).into_response()
}

fn unknown_upload() -> Response {
    refuse_as(
        StatusCode::NOT_FOUND,
        Some(NO_UPLOAD),
        "the instance holds no such upload",
    )
}

pub(crate) async fn put_part(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path((upload_id, part)): Path<(String, u32)>,
    body: Bytes,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let Ok(upload_id) = DocumentUploadId::try_new(upload_id) else {
        return unknown_upload();
    };
    let mut mobile = lock(&state.mobile);
    let Some(upload) = mobile.uploads.get_mut(&upload_id) else {
        return unknown_upload();
    };
    if upload.status != OPEN {
        return refuse_as(
            StatusCode::CONFLICT,
            Some(NOT_OPEN),
            "the upload is not open",
        );
    }
    let Some(range) = upload.part_range(part) else {
        return refuse_as(
            StatusCode::BAD_REQUEST,
            Some(BAD_PART),
            &format!("the upload has no part {part}"),
        );
    };
    let length = u64::try_from(body.len()).unwrap_or(u64::MAX);
    if length != range.end - range.start {
        return refuse_as(
            StatusCode::BAD_REQUEST,
            Some(BAD_PART),
            &format!(
                "part {part} is {} bytes, not {length}",
                range.end - range.start
            ),
        );
    }
    if !upload.received_parts.contains(&part) {
        upload.received_parts.push(part);
        upload.received_parts.sort_unstable();
        upload.received_bytes = upload.received_bytes.saturating_add(length);
    }
    upload.missing_parts.retain(|missing| *missing != part);
    let answer = DriveUploadPart {
        part_number: part,
        size_bytes: length,
        sha256: content_hash(&body).as_str().to_owned(),
    };
    mobile.upload_parts.insert((upload_id, part), body.to_vec());
    drop(mobile);
    Json(answer).into_response()
}

pub(crate) async fn complete(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Path(upload_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let Ok(upload_id) = DocumentUploadId::try_new(upload_id) else {
        return unknown_upload();
    };
    let mut mobile = lock(&state.mobile);
    let Some(upload) = mobile.uploads.get(&upload_id).cloned() else {
        return unknown_upload();
    };
    if upload.status != OPEN {
        return refuse_as(
            StatusCode::CONFLICT,
            Some(NOT_OPEN),
            "the upload is not open",
        );
    }
    if !upload.missing_parts.is_empty() {
        return refuse_as(
            StatusCode::CONFLICT,
            Some(INCOMPLETE),
            &format!("parts {:?} are missing", upload.missing_parts),
        );
    }
    let mut whole = Vec::new();
    for part in 1..=upload.part_count {
        if let Some(bytes) = mobile.upload_parts.get(&(upload_id.clone(), part)) {
            whole.extend_from_slice(bytes);
        }
    }
    let blob_ref = content_hash(&whole).as_str().to_owned();
    if blob_ref != upload.sha256 {
        return refuse_as(
            StatusCode::UNPROCESSABLE_ENTITY,
            Some(HASH_MISMATCH),
            "the joined parts do not hash to the declared SHA-256",
        );
    }
    if let Some(held) = mobile.uploads.get_mut(&upload_id) {
        held.status = COMPLETED.to_owned();
        held.blob_ref = Some(blob_ref.clone());
    }
    drop(mobile);
    Json(DriveBlob {
        upload_id,
        blob_ref,
        size_bytes: upload.size,
        mime: upload.mime,
        deduplicated: Some(false),
    })
    .into_response()
}
