//! Managing the Drive: a folder made, renamed, moved and deleted; a scripted
//! document renamed, moved, trashed and restored; a completed upload imported
//! as a document; and an imported document's bytes.
//!
//! A new folder and an imported document belong to the signed-in user. An
//! update changes only the keys its body names; `folder_id` or `parent_id`
//! sent as `null` moves to the top level. A trashed document leaves the
//! listing and its routes until it is restored. An import names the blob of a
//! completed upload and answers the document and its first revision; only an
//! imported document has bytes to serve, under its head revision as the
//! entity tag. Anything the script does not hold is flagged as unscripted.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use chrono::{SecondsFormat, Utc};
use serde::Deserialize;
use serde_json::Value;
use systemprompt_identifiers::{DocumentFolderId, DocumentId, DocumentRevisionId};
use systemprompt_models::documents::client::{
    DriveCreated, DriveDetail, DriveDocument, DriveFolder, DriveRevision,
};

use super::{refuse, session, unscripted};
use crate::mobile::{DocumentScript, MobileStore};
use crate::state::{Admitted, InstanceState, lock};

const DOCUMENT: &str = "document";
const FOLDER: &str = "document folder";
const BLOB: &str = "blob";
const NAME: &str = "name";
const FOLDER_ID: &str = "folder_id";
const PARENT_ID: &str = "parent_id";
const CONTENT_SHA256: &str = "x-document-content-sha256";

#[derive(Debug, Deserialize)]
pub(crate) struct NewFolder {
    name: String,
    #[serde(default)]
    parent_id: Option<DocumentFolderId>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Import {
    blob_ref: String,
    name: String,
    #[serde(default)]
    folder_id: Option<DocumentFolderId>,
}

enum Move {
    Stay,
    To(Option<DocumentFolderId>),
}

fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

// JSON: an update body, read key by key so an absent key and a null differ.
fn moved(body: &Value, key: &str) -> Result<Move, Response> {
    match body.get(key) {
        None => Ok(Move::Stay),
        Some(Value::Null) => Ok(Move::To(None)),
        Some(Value::String(id)) => DocumentFolderId::try_new(id.as_str())
            .map(|folder| Move::To(Some(folder)))
            .map_err(|_bad| refuse(StatusCode::BAD_REQUEST, "the folder is not a folder id")),
        Some(_) => Err(refuse(
            StatusCode::BAD_REQUEST,
            "the folder is not a folder id",
        )),
    }
}

// JSON: an update body, read key by key.
fn renamed(body: &Value) -> Option<String> {
    body.get(NAME).and_then(Value::as_str).map(str::to_owned)
}

pub(crate) async fn create_folder(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Json(request): Json<NewFolder>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let at = now();
    let folder = DriveFolder {
        id: DocumentFolderId::generate(),
        parent_id: request.parent_id,
        name: request.name,
        owner_user_id: state.user.user_id.clone(),
        agent_edit_policy: None,
        created_at: at.clone(),
        updated_at: at,
    };
    lock(&state.mobile).document_folders.push(folder.clone());
    (StatusCode::CREATED, Json(folder)).into_response()
}

pub(crate) async fn update_folder(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(folder_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let target = match moved(&body, PARENT_ID) {
        Ok(target) => target,
        Err(refused) => return refused,
    };
    let mut mobile = lock(&state.mobile);
    let updated = mobile
        .document_folders
        .iter_mut()
        .find(|held| held.id.as_str() == folder_id)
        .map(|held| {
            if let Some(name) = renamed(&body) {
                held.name = name;
            }
            if let Move::To(parent) = target {
                held.parent_id = parent;
            }
            held.updated_at = now();
            held.clone()
        });
    drop(mobile);
    updated.map_or_else(
        || unscripted(&state, &admitted, FOLDER, &folder_id),
        |folder| Json(folder).into_response(),
    )
}

pub(crate) async fn delete_folder(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(folder_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let before = mobile.document_folders.len();
    mobile
        .document_folders
        .retain(|held| held.id.as_str() != folder_id);
    let removed = mobile.document_folders.len() < before;
    drop(mobile);
    if removed {
        StatusCode::NO_CONTENT.into_response()
    } else {
        unscripted(&state, &admitted, FOLDER, &folder_id)
    }
}

pub(crate) async fn update(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let target = match moved(&body, FOLDER_ID) {
        Ok(target) => target,
        Err(refused) => return refused,
    };
    let mut mobile = lock(&state.mobile);
    let updated = mobile.documents.get_mut(&document_id).map(|held| {
        let document = &mut held.detail.document;
        if let Some(name) = renamed(&body) {
            document.name = name;
        }
        if let Move::To(folder) = target {
            document.folder_id = folder;
        }
        document.updated_at = now();
        document.clone()
    });
    drop(mobile);
    updated.map_or_else(
        || unscripted(&state, &admitted, DOCUMENT, &document_id),
        |document| Json(document).into_response(),
    )
}

pub(crate) async fn trash(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let trashed = mobile.documents.remove(&document_id);
    let found = trashed.is_some();
    if let Some(document) = trashed {
        mobile.trashed.insert(document_id.clone(), document);
    }
    drop(mobile);
    if found {
        StatusCode::NO_CONTENT.into_response()
    } else {
        unscripted(&state, &admitted, DOCUMENT, &document_id)
    }
}

pub(crate) async fn untrash(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let restored = mobile.trashed.remove(&document_id).map(|document| {
        let listed = document.detail.document.clone();
        mobile.hold_document(document);
        listed
    });
    drop(mobile);
    restored.map_or_else(
        || unscripted(&state, &admitted, DOCUMENT, &document_id),
        |document| Json(document).into_response(),
    )
}

fn blob(mobile: &MobileStore, blob_ref: &str) -> Option<(String, Vec<u8>)> {
    let upload = mobile
        .uploads
        .values()
        .find(|upload| upload.blob_ref.as_deref() == Some(blob_ref))?;
    let mut whole = Vec::new();
    for part in 1..=upload.part_count {
        if let Some(bytes) = mobile.upload_parts.get(&(upload.upload_id.clone(), part)) {
            whole.extend_from_slice(bytes);
        }
    }
    Some((upload.mime.clone(), whole))
}

pub(crate) async fn import(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Json(request): Json<Import>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mut mobile = lock(&state.mobile);
    let Some((mime, bytes)) = blob(&mobile, &request.blob_ref) else {
        drop(mobile);
        return unscripted(&state, &admitted, BLOB, &request.blob_ref);
    };
    let id = DocumentId::generate();
    let head = DocumentRevisionId::generate();
    let owner = state.user.user_id.clone();
    let at = now();
    let document = DriveDocument {
        id: id.clone(),
        folder_id: request.folder_id,
        name: request.name,
        format: "binary".to_owned(),
        mime_type: mime,
        head_revision_id: head.clone(),
        template_id: None,
        owner_user_id: owner.clone(),
        created_at: at.clone(),
        updated_at: at.clone(),
        size_bytes: u64::try_from(bytes.len()).ok(),
        my_access: None,
    };
    let revision = DriveRevision {
        id: head,
        document_id: id.clone(),
        parent_revision_id: None,
        content_sha256: request.blob_ref,
        author_user_id: owner,
        actor_kind: "user".to_owned(),
        origin_kind: "import".to_owned(),
        message: None,
        created_at: at,
    };
    mobile.hold_document(DocumentScript::new(DriveDetail {
        document: document.clone(),
        head: revision.clone(),
        my_access: "owner".to_owned(),
        folder_path: None,
    }));
    mobile.document_bytes.insert(id.as_str().to_owned(), bytes);
    drop(mobile);
    (
        StatusCode::CREATED,
        Json(DriveCreated { document, revision }),
    )
        .into_response()
}

pub(crate) async fn content(
    State(state): State<Arc<InstanceState>>,
    Extension(admitted): Extension<Admitted>,
    headers: HeaderMap,
    Path(document_id): Path<String>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let mobile = lock(&state.mobile);
    let held = mobile
        .documents
        .get(&document_id)
        .zip(mobile.document_bytes.get(&document_id))
        .map(|(document, bytes)| (document.detail.clone(), bytes.clone()));
    drop(mobile);
    let Some((detail, bytes)) = held else {
        return unscripted(&state, &admitted, "document content", &document_id);
    };
    (
        [
            (header::CONTENT_TYPE.as_str(), detail.document.mime_type),
            (header::ETAG.as_str(), format!("\"{}\"", detail.head.id)),
            (CONTENT_SHA256, detail.head.content_sha256),
        ],
        bytes,
    )
        .into_response()
}
