//! One document and its comments, from the documents the script holds.
//!
//! A read answers the scripted detail. The comments route lists the
//! document's comments and adds one from a `CommentRequest`, written by the
//! signed-in user; a reply names a parent the document holds. A document
//! the script does not hold is flagged as unscripted.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{SecondsFormat, Utc};
use systemprompt_identifiers::DocumentCommentId;
use systemprompt_models::documents::client::{CommentRequest, DriveComment, DriveComments};

use super::{refuse, session, unscripted};
use crate::state::{Admitted, InstanceState, lock};

const DOCUMENT: &str = "document";

pub(crate) async fn read(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let detail = lock(&state.mobile)
        .documents
        .get(&document_id)
        .map(|document| document.detail.clone());
    detail.map_or_else(
        || unscripted(&state, &admitted, DOCUMENT, &document_id),
        |detail| Json(detail).into_response(),
    )
}

pub(crate) async fn comments(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let comments = lock(&state.mobile)
        .documents
        .get(&document_id)
        .map(|document| document.comments.clone());
    comments.map_or_else(
        || unscripted(&state, &admitted, DOCUMENT, &document_id),
        |comments| Json(DriveComments { comments }).into_response(),
    )
}

pub(crate) async fn comment(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
    Json(request): Json<CommentRequest>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let Some(document) = mobile.documents.get_mut(&document_id) else {
        drop(mobile);
        return unscripted(&state, &admitted, DOCUMENT, &document_id);
    };
    if let Some(parent) = &request.parent_id
        && !document.comments.iter().any(|held| &held.id == parent)
    {
        return refuse(
            StatusCode::NOT_FOUND,
            "the reply names a comment this document does not hold",
        );
    }
    let comment = DriveComment {
        id: DocumentCommentId::generate(),
        anchor: request.anchor,
        author_user_id: state.user.user_id.clone(),
        body: request.body,
        parent_id: request.parent_id,
        created_at: Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true),
        resolved_at: None,
        resolved_by: None,
    };
    document.comments.push(comment.clone());
    drop(mobile);
    (StatusCode::CREATED, Json(comment)).into_response()
}
