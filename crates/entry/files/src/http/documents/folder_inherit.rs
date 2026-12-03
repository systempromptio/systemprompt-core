//! `/api/v1/document-folders/{id}/inherit`: whether a folder takes the
//! grants of the folders above it. `GET` needs view; `PUT` needs share and
//! takes `{"inherit_grants": bool}`. A folder that does not inherit keeps its
//! own grants, and the folders and documents below it keep theirs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::{Path, State};
use axum::{Extension, Json};
use systemprompt_identifiers::DocumentFolderId;
use systemprompt_models::RequestContext;
use systemprompt_models::documents::client::{FolderInherit, FolderInheritRequest};

use super::DocumentsState;
use super::caller::caller;
use systemprompt_documents::http::error::DocumentsResult;

pub(super) async fn get_inherit(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<String>,
) -> DocumentsResult<Json<FolderInherit>> {
    let who = caller(&state, &req_ctx).await?;
    let folder_id = DocumentFolderId::try_new(&id)?;
    let inherit_grants = state
        .service
        .folder_inherit(&who.user, &folder_id, &who.trace)
        .await?;
    Ok(Json(FolderInherit {
        folder_id,
        inherit_grants,
    }))
}

pub(super) async fn put_inherit(
    State(state): State<DocumentsState>,
    Extension(req_ctx): Extension<RequestContext>,
    Path(id): Path<String>,
    Json(body): Json<FolderInheritRequest>,
) -> DocumentsResult<Json<FolderInherit>> {
    let who = caller(&state, &req_ctx).await?;
    let folder_id = DocumentFolderId::try_new(&id)?;
    let inherit_grants = state
        .service
        .set_folder_inherit(&who.user, &folder_id, body.inherit_grants, &who.trace)
        .await?;
    Ok(Json(FolderInherit {
        folder_id,
        inherit_grants,
    }))
}
