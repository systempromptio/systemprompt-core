//! `GET /api/v1/documents/{id}/thumbnail`: a Drive thumbnail.
//!
//! The caller is resolved and the document read through [`DocumentService`]
//! exactly as `/{id}/content` does, so a thumbnail is visible to whoever may
//! read the content and to no one else. A raster image answers a PNG
//! downscaled to fit the requested box (rendered off the async runtime and
//! cached by content hash and size); every other document answers a typed
//! placeholder as JSON. The `ETag` names the size and the content hash and a
//! matching `If-None-Match` is `304`.
//!
//! [`DocumentService`]: systemprompt_files::documents::DocumentService
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::request::Parts;
use axum::http::{HeaderName, HeaderValue, Method, header};
use axum::response::{IntoResponse, Response};
use futures_util::TryStreamExt;
use serde::Deserialize;
use systemprompt_documents::http::error::DocumentsResult;
use systemprompt_documents::http::headers::none_match;
use systemprompt_documents::thumbnails::{
    RenderedThumbnail, THUMBNAIL_CACHE_CONTROL, THUMBNAIL_CONTENT_TYPE, THUMBNAIL_SOURCE_LIMIT,
    ThumbnailCache, ThumbnailPlan, ThumbnailRefusal, cached_thumbnail, plan, requested_size,
    thumbnail_etag,
};
use systemprompt_files::documents::service::StreamRequest;
use systemprompt_identifiers::ContentHash;
use systemprompt_models::documents::client::{
    THUMBNAIL_EDGE_HEADER, THUMBNAIL_KIND_HEADER, ThumbnailSize,
};
use systemprompt_traits::FileByteStream;

use super::DocumentsState;
use super::caller::caller;
use super::content::{request_context, revision_id};
use super::items::document_id;
use crate::http::error::ApiHttpError;
use crate::http::user_content::{USER_CONTENT_CSP, harden};

#[derive(Debug, Deserialize)]
pub(super) struct ThumbnailQuery {
    size: Option<String>,
    revision: Option<String>,
}

fn refused(refusal: ThumbnailRefusal) -> ApiHttpError {
    match refusal {
        ThumbnailRefusal::Encode | ThumbnailRefusal::Interrupted => {
            ApiHttpError::internal("thumbnail render", refusal)
        },
        other => ApiHttpError::bad_request(other.to_string()),
    }
}

async fn collect(body: FileByteStream) -> Result<Vec<u8>, ApiHttpError> {
    let limit = usize::try_from(THUMBNAIL_SOURCE_LIMIT).unwrap_or(usize::MAX);
    body.map_err(|error| ApiHttpError::internal("thumbnail source read", error))
        .try_fold(Vec::new(), |mut bytes, chunk| async move {
            if bytes.len() + chunk.len() > limit {
                return Err(refused(ThumbnailRefusal::SourceTooLarge {
                    size: (bytes.len() + chunk.len()) as u64,
                    limit: THUMBNAIL_SOURCE_LIMIT,
                }));
            }
            bytes.extend_from_slice(&chunk);
            Ok(bytes)
        })
        .await
}

async fn rendered(
    cache: &ThumbnailCache,
    hash: &ContentHash,
    size: ThumbnailSize,
    body: FileByteStream,
) -> Result<Arc<RenderedThumbnail>, ApiHttpError> {
    cached_thumbnail(cache, hash, size, || collect(body))
        .await?
        .map_err(refused)
}

pub(super) async fn thumbnail(
    State(state): State<DocumentsState>,
    Path(id): Path<String>,
    Query(query): Query<ThumbnailQuery>,
    parts: Parts,
) -> DocumentsResult<Response> {
    let who = caller(&state, request_context(&parts)?).await?;
    let id = document_id(&id)?;
    let revision = revision_id(query.revision.as_deref())?;
    let size = requested_size(query.size.as_deref()).map_err(refused)?;
    let view = state.service.get(&who.user, &id, &who.trace).await?;
    let request = StreamRequest {
        document: &id,
        revision: revision.as_ref(),
        range: None,
    };
    let (revision, read) = state
        .service
        .open_stream(&who.user, request, &who.trace)
        .await?;
    let source = read
        .metadata
        .size_bytes
        .and_then(|bytes| u64::try_from(bytes).ok());
    let planned = plan(&view.document.mime_type, source, size).map_err(refused)?;
    let tag = thumbnail_etag(&revision.content_sha256, &planned);
    let head = parts.method == Method::HEAD;
    let mut response = if none_match(&parts.headers, &tag) {
        axum::http::StatusCode::NOT_MODIFIED.into_response()
    } else {
        match &planned {
            ThumbnailPlan::Image { size } => {
                let body = if head {
                    Body::empty()
                } else {
                    let png = rendered(
                        &state.thumbnails,
                        &revision.content_sha256,
                        *size,
                        read.body,
                    )
                    .await?;
                    Body::from(png.png.clone())
                };
                let mut response = Response::new(body);
                set(&mut response, header::CONTENT_TYPE, THUMBNAIL_CONTENT_TYPE);
                set(
                    &mut response,
                    HeaderName::from_static(THUMBNAIL_KIND_HEADER),
                    "image",
                );
                set(
                    &mut response,
                    HeaderName::from_static(THUMBNAIL_EDGE_HEADER),
                    &size.max_edge().to_string(),
                );
                response
            },
            ThumbnailPlan::Placeholder(placeholder) => {
                let mut response = Json(placeholder).into_response();
                set(
                    &mut response,
                    HeaderName::from_static(THUMBNAIL_KIND_HEADER),
                    placeholder.kind.as_str(),
                );
                response
            },
        }
    };
    set(&mut response, header::ETAG, &tag);
    set(
        &mut response,
        header::CACHE_CONTROL,
        THUMBNAIL_CACHE_CONTROL,
    );
    set(&mut response, header::VARY, "Authorization, Cookie");
    harden(&mut response, HeaderValue::from_static(USER_CONTENT_CSP));
    Ok(response)
}

fn set(response: &mut Response, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().insert(name, value);
    }
}
