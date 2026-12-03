//! A document's life after it is made: renaming and moving it or a folder,
//! trashing and untrashing it, copying it, handing it to another owner and
//! restoring an earlier revision as a new one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use serde::Serialize;
use systemprompt_identifiers::{
    ContextId, DocumentFolderId, DocumentId, DocumentRevisionId, UserId,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::EditOp;
use systemprompt_models::documents::client::{
    DriveCreated, DriveDocument, DriveFolder, EditRequest, FolderInherit, FolderInheritRequest,
};

use super::DriveClient;
use super::types::EditOutcome;
use crate::error::DriveError;
use crate::http::Call;

const UPDATE: &str = "PATCH /api/v1/documents/{id}";
const TRASH: &str = "DELETE /api/v1/documents/{id}";
const UNTRASH: &str = "POST /api/v1/documents/{id}/untrash";
const COPY: &str = "POST /api/v1/documents/{id}/copy";
const TRANSFER: &str = "POST /api/v1/documents/{id}/transfer";
const UPDATE_FOLDER: &str = "PATCH /api/v1/document-folders/{id}";
const FOLDER_INHERIT: &str = "PUT /api/v1/document-folders/{id}/inherit";

#[derive(Debug, Serialize)]
struct UpdateBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder_id: Option<Option<&'a DocumentFolderId>>,
}

#[derive(Debug, Serialize)]
struct FolderUpdateBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_id: Option<Option<&'a DocumentFolderId>>,
}

#[derive(Debug, Serialize)]
struct CopyBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder_id: Option<&'a DocumentFolderId>,
}

#[derive(Debug, Serialize)]
struct TransferBody<'a> {
    transfer_to: &'a UserId,
}

fn restore_request(
    revision: &DocumentRevisionId,
    head: Option<&DocumentRevisionId>,
) -> EditRequest {
    EditRequest {
        ops: vec![EditOp::Restore {
            revision_id: revision.clone(),
        }],
        base_revision: head.cloned(),
        mode: None,
        op_id: None,
        message: Some("restore".to_owned()),
    }
}

impl DriveClient {
    pub async fn rename(&self, id: &DocumentId, name: &str) -> Result<DriveDocument, DriveError> {
        self.update(
            id,
            &UpdateBody {
                name: Some(name),
                folder_id: None,
            },
        )
        .await
    }

    pub async fn move_document(
        &self,
        id: &DocumentId,
        folder: Option<&DocumentFolderId>,
    ) -> Result<DriveDocument, DriveError> {
        self.update(
            id,
            &UpdateBody {
                name: None,
                folder_id: Some(folder),
            },
        )
        .await
    }

    async fn update(
        &self,
        id: &DocumentId,
        body: &UpdateBody<'_>,
    ) -> Result<DriveDocument, DriveError> {
        let call = Call::new(Method::PATCH, self.document_url(id, &[])?, UPDATE).json(body)?;
        self.json(call, &[200]).await
    }

    pub async fn rename_folder(
        &self,
        id: &DocumentFolderId,
        name: &str,
    ) -> Result<DriveFolder, DriveError> {
        self.update_folder(
            id,
            &FolderUpdateBody {
                name: Some(name),
                parent_id: None,
            },
        )
        .await
    }

    pub async fn move_folder(
        &self,
        id: &DocumentFolderId,
        parent: Option<&DocumentFolderId>,
    ) -> Result<DriveFolder, DriveError> {
        self.update_folder(
            id,
            &FolderUpdateBody {
                name: None,
                parent_id: Some(parent),
            },
        )
        .await
    }

    async fn update_folder(
        &self,
        id: &DocumentFolderId,
        body: &FolderUpdateBody<'_>,
    ) -> Result<DriveFolder, DriveError> {
        let folder = id.to_string();
        let url = self.url(ApiPaths::DOCUMENT_FOLDERS, &[folder.as_str()])?;
        let call = Call::new(Method::PATCH, url, UPDATE_FOLDER).json(body)?;
        self.json(call, &[200]).await
    }

    pub async fn set_folder_inherit(
        &self,
        id: &DocumentFolderId,
        inherit_grants: bool,
    ) -> Result<FolderInherit, DriveError> {
        let folder = id.to_string();
        let url = self.url(ApiPaths::DOCUMENT_FOLDERS, &[folder.as_str(), "inherit"])?;
        let call = Call::new(Method::PUT, url, FOLDER_INHERIT)
            .json(&FolderInheritRequest { inherit_grants })?;
        self.json(call, &[200]).await
    }

    pub async fn trash(&self, id: &DocumentId) -> Result<(), DriveError> {
        let call = Call::new(Method::DELETE, self.document_url(id, &[])?, TRASH);
        self.answer(call, &[200, 204]).await.map(|_| ())
    }

    pub async fn untrash(&self, id: &DocumentId) -> Result<DriveDocument, DriveError> {
        let call = Call::new(Method::POST, self.document_url(id, &["untrash"])?, UNTRASH)
            .json(&super::EmptyBody {})?;
        self.json(call, &[200]).await
    }

    pub async fn copy(
        &self,
        id: &DocumentId,
        name: Option<&str>,
        folder: Option<&DocumentFolderId>,
        context_id: Option<&ContextId>,
    ) -> Result<DriveCreated, DriveError> {
        let call = Call::new(Method::POST, self.document_url(id, &["copy"])?, COPY)
            .json(&CopyBody {
                name,
                folder_id: folder,
            })?
            .context(context_id);
        self.json(call, &[201]).await
    }

    pub async fn transfer(
        &self,
        id: &DocumentId,
        to: &UserId,
    ) -> Result<DriveDocument, DriveError> {
        let call = Call::new(
            Method::POST,
            self.document_url(id, &["transfer"])?,
            TRANSFER,
        )
        .json(&TransferBody { transfer_to: to })?;
        self.json(call, &[200]).await
    }

    pub async fn restore(
        &self,
        id: &DocumentId,
        revision: &DocumentRevisionId,
        head: Option<&DocumentRevisionId>,
        context_id: Option<&ContextId>,
    ) -> Result<EditOutcome, DriveError> {
        self.edit(id, &restore_request(revision, head), context_id)
            .await
    }
}
