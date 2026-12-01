//! One document, its body and its comments, from the documents the script
//! holds, and the people the Drive names.
//!
//! A read answers the scripted detail; a document seeded into the Drive sync
//! store by path (`--document PATH=FILE`) is read as the detail its listing
//! entry and head revision make, under the id the listing names. A body read
//! (`view=outline`) answers the scripted outline; a document scripted without
//! one, and any other view, is flagged as unscripted. The people lookup answers
//! the scripted people among the comma-separated `ids`, leaving out the others.
//! Resolving a comment stamps `resolved_at` and `resolved_by` (the signed-in
//! user); reopening clears both. Each answers the comment. The comments route
//! lists the document's comments and adds one from a `CommentRequest`, written
//! by the signed-in user; a reply names a parent the document holds. A document
//! the script does not hold is flagged as unscripted.

use std::sync::Arc;

use std::collections::BTreeMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{SecondsFormat, Utc};
use systemprompt_identifiers::DocumentCommentId;
use systemprompt_models::documents::client::{
    CommentRequest, DriveComment, DriveComments, DriveDetail, DrivePeople, DriveRevision,
};

use super::{refuse, session, unscripted};
use crate::state::{Admitted, InstanceState, lock};

const DOCUMENT: &str = "document";
const OUTLINE: &str = "document outline";
const VIEW: &str = "view";
const OUTLINE_VIEW: &str = "outline";
const IDS: &str = "ids";

pub(crate) async fn outline(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let outline = (query.get(VIEW).map(String::as_str) == Some(OUTLINE_VIEW))
        .then(|| {
            lock(&state.mobile)
                .documents
                .get(&document_id)
                .and_then(|document| document.outline.clone())
        })
        .flatten();
    outline.map_or_else(
        || unscripted(&state, &admitted, OUTLINE, &document_id),
        |outline| Json(outline).into_response(),
    )
}

pub(crate) async fn people(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let Some(ids) = query.get(IDS) else {
        return refuse(StatusCode::BAD_REQUEST, "ids needs at least one user id");
    };
    let wanted: Vec<&str> = ids.split(',').map(str::trim).collect();
    let people = lock(&state.mobile)
        .people
        .iter()
        .filter(|person| wanted.contains(&person.user_id.as_str()))
        .cloned()
        .collect();
    Json(DrivePeople { people }).into_response()
}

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
        .map(|document| document.detail.clone())
        .or_else(|| seeded(&state, &document_id));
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
        author_name: None,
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

pub(crate) async fn resolve(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path((document_id, comment_id)): Path<(String, String)>,
) -> Response {
    settle(
        &state,
        &admitted,
        &headers,
        &document_id,
        &comment_id,
        false,
    )
}

pub(crate) async fn reopen(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path((document_id, comment_id)): Path<(String, String)>,
) -> Response {
    settle(&state, &admitted, &headers, &document_id, &comment_id, true)
}

fn settle(
    state: &InstanceState,
    admitted: &Admitted,
    headers: &HeaderMap,
    document_id: &str,
    comment_id: &str,
    reopen: bool,
) -> Response {
    if let Err(refused) = session(state, headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let settled = mobile.documents.get_mut(document_id).and_then(|document| {
        document
            .comments
            .iter_mut()
            .find(|held| held.id.as_str() == comment_id)
            .map(|held| {
                if reopen {
                    held.resolved_at = None;
                    held.resolved_by = None;
                } else {
                    held.resolved_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));
                    held.resolved_by = Some(state.user.user_id.as_str().to_owned());
                }
                held.clone()
            })
    });
    drop(mobile);
    settled.map_or_else(
        || unscripted(state, admitted, "comment", comment_id),
        |comment| Json(comment).into_response(),
    )
}

fn seeded(state: &InstanceState, document_id: &str) -> Option<DriveDetail> {
    let entry = lock(&state.drive).entry(document_id)?;
    let document = super::drive::listed(state, &entry);
    let head = DriveRevision {
        id: entry.head_revision_id.clone(),
        document_id: entry.document_id.clone(),
        parent_revision_id: None,
        content_sha256: entry.content_sha256.as_str().to_owned(),
        author_user_id: state.user.user_id.clone(),
        actor_kind: "user".to_owned(),
        origin_kind: "edit".to_owned(),
        message: None,
        created_at: document.updated_at.clone(),
    };
    Some(DriveDetail {
        document,
        head,
        my_access: "owner".to_owned(),
        folder_path: None,
    })
}
