//! The Drive's browsing listing under `/api/v1/documents` and
//! `/api/v1/document-folders`, read from the same in-memory store the sync
//! feed serves.
//!
//! A session token is required. Every document of the sync store is listed at
//! the top level; every document a phone script holds is listed under its own
//! id, in the folder its detail names, so a listed document is the one its
//! read answers. The scripted folders are listed inside their parent. A
//! `folder` lists inside that folder, a `query` matches by name, and the
//! documents are paged as the session list is: at most `limit` (50 by
//! default), the cursor being the offset of the next page; folders come with
//! the first page. The folder listing route is empty. Answering at all is what
//! tells the app the instance has a Drive.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path as FilePath;
use std::sync::Arc;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::SecondsFormat;
use systemprompt_identifiers::DocumentFolderId;
use systemprompt_models::documents::DriveEntry;
use systemprompt_models::documents::client::{DriveDocument, DriveFolder, DriveListing};

use crate::routes::{refuse, session};
use crate::state::{InstanceState, lock};

const QUERY: &str = "query";
const FOLDER: &str = "folder";
const CURSOR: &str = "cursor";
const LIMIT: &str = "limit";
const DEFAULT_PAGE: usize = 50;

pub(crate) async fn documents(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    let wanted = query.get(QUERY).map(|text| text.trim().to_lowercase());
    let named = |name: &str| {
        wanted
            .as_deref()
            .is_none_or(|text| name.to_lowercase().contains(text))
    };
    let folder = match query.get(FOLDER).map(DocumentFolderId::try_new).transpose() {
        Ok(folder) => folder,
        Err(_bad) => return refuse(StatusCode::BAD_REQUEST, "the folder is not a folder id"),
    };
    let offset = match query.get(CURSOR).map(|cursor| cursor.parse::<usize>()) {
        None => 0,
        Some(Ok(offset)) => offset,
        Some(Err(_bad)) => return refuse(StatusCode::BAD_REQUEST, "the cursor is not this list's"),
    };
    let limit = match query.get(LIMIT).map(|limit| limit.parse::<usize>()) {
        None => DEFAULT_PAGE,
        Some(Ok(limit)) => limit.max(1),
        Some(Err(_bad)) => return refuse(StatusCode::BAD_REQUEST, "the limit is not a number"),
    };
    let synced: Vec<DriveDocument> = if folder.is_none() {
        lock(&state.drive)
            .documents
            .values()
            .map(|entry| listed(&state, entry))
            .collect()
    } else {
        Vec::new()
    };
    let mobile = lock(&state.mobile);
    let scripted = mobile
        .documents
        .values()
        .map(|document| document.detail.document.clone())
        .filter(|document| document.folder_id == folder);
    let matching: Vec<DriveDocument> = synced
        .into_iter()
        .chain(scripted)
        .filter(|document| named(&document.name))
        .collect();
    let folders: Vec<DriveFolder> = if offset == 0 {
        mobile
            .document_folders
            .iter()
            .filter(|held| held.parent_id == folder && named(&held.name))
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    drop(mobile);
    let total = matching.len();
    let documents: Vec<DriveDocument> = matching.into_iter().skip(offset).take(limit).collect();
    let next = offset.saturating_add(documents.len());
    Json(DriveListing {
        folders,
        documents,
        next_cursor: (next < total).then(|| next.to_string()),
    })
    .into_response()
}

pub(crate) async fn folders(
    State(state): State<Arc<InstanceState>>,
    headers: HeaderMap,
) -> Response {
    if let Err(refused) = session(&state, &headers) {
        return refused;
    }
    Json(DriveListing::default()).into_response()
}

pub(crate) fn listed(state: &InstanceState, entry: &DriveEntry) -> DriveDocument {
    let name = FilePath::new(&entry.path)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or(&entry.path)
        .to_owned();
    let updated_at = entry.updated_at.to_rfc3339_opts(SecondsFormat::Secs, true);
    DriveDocument {
        id: entry.document_id.clone(),
        folder_id: None,
        name,
        format: entry.format.as_str().to_owned(),
        mime_type: entry.format.mime_type().to_owned(),
        head_revision_id: entry.head_revision_id.clone(),
        template_id: None,
        owner_user_id: state.user.user_id.clone(),
        created_at: updated_at.clone(),
        updated_at,
        size_bytes: Some(entry.size_bytes),
        my_access: None,
    }
}
