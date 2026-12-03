//! The file routes: a document's files, an upload as the raw request body,
//! and serving one file to a reader, whole or streamed.
//!
//! A file is served with the type recorded for it. Only what the backend
//! marks `inline` (raster images) is `inline`; everything else, SVG and HTML
//! included, is an `attachment`. Every file goes out with
//! `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox` and
//! `Cache-Control: private, no-store`, so a browser never runs what it holds.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use systemprompt_identifiers::{KnowledgeAssetId, KnowledgeDocumentId};
use systemprompt_models::knowledge::exchange::{
    KnowledgeAssetList, KnowledgeAssetUploaded, KnowledgeAssetView,
};

use super::params::UploadParams;
use super::{KnowledgeHttpError, OpenKnowledge};
use crate::backend::{KnowledgeAssetBytes, KnowledgeAssetStream, KnowledgeUpload};

pub async fn list(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
) -> Result<Json<KnowledgeAssetList>, KnowledgeHttpError> {
    Ok(Json(
        open.backend.list_assets(&open.caller, &document).await?,
    ))
}

pub async fn upload(
    open: OpenKnowledge,
    Path(document): Path<KnowledgeDocumentId>,
    Query(params): Query<UploadParams>,
    body: Bytes,
) -> Result<(StatusCode, Json<KnowledgeAssetUploaded>), KnowledgeHttpError> {
    let upload = KnowledgeUpload {
        name: params.name,
        bytes: body.to_vec(),
    };
    let uploaded = open
        .backend
        .upload_asset(&open.caller, &document, upload)
        .await?;
    Ok((StatusCode::CREATED, Json(uploaded)))
}

pub async fn serve(
    open: OpenKnowledge,
    Path(asset): Path<KnowledgeAssetId>,
) -> Result<Response, KnowledgeHttpError> {
    let file = open.backend.open_asset(&open.caller, &asset).await?;
    Ok(served(file))
}

pub async fn stream(
    open: OpenKnowledge,
    Path(asset): Path<KnowledgeAssetId>,
) -> Result<Response, KnowledgeHttpError> {
    let file = open.backend.stream_asset(&open.caller, &asset).await?;
    Ok(streamed(file))
}

#[must_use]
pub fn served(file: KnowledgeAssetBytes) -> Response {
    let mut response = (StatusCode::OK, file.bytes).into_response();
    guard(&mut response, &file.asset);
    response
}

#[must_use]
pub fn streamed(file: KnowledgeAssetStream) -> Response {
    let mut response = (StatusCode::OK, Body::from_stream(file.body)).into_response();
    guard(&mut response, &file.asset);
    response
}

fn guard(response: &mut Response, asset: &KnowledgeAssetView) {
    let disposition = if asset.inline { "inline" } else { "attachment" };
    let content_type = HeaderValue::from_str(&asset.mimetype)
        .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream"));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, content_type);
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static(disposition),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("sandbox"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
}
