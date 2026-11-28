//! The agents list and opening an attachment upload.
//!
//! `POST` on the uploads route reads an `OpenUploadRequest` and checks it
//! against the attachment limits the discovery document reports: with none
//! the instance accepts no attachment; a size over `max_bytes` is refused
//! with 413 and a type the limits do not admit with 415, each before any
//! byte is sent. An accepted upload is held open with every part missing.
//! The part and completion routes have no route constant in the contract,
//! so the instance does not serve them.

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{SecondsFormat, TimeDelta, Utc};
use systemprompt_identifiers::DocumentUploadId;
use systemprompt_models::api::CollectionResponse;
use systemprompt_models::documents::client::{DriveUpload, INLINE_UPLOAD_LIMIT, OpenUploadRequest};

use super::{refuse_as, session};
use crate::state::{InstanceState, lock};

const NO_ATTACHMENTS: &str = "attachments_disabled";
const TOO_LARGE: &str = "upload_too_large";
const UNSUPPORTED: &str = "unsupported_attachment_type";
const OPEN: &str = "open";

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
