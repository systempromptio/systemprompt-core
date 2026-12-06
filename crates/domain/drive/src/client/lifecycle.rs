//! A document's life after it is made: renaming and moving it or a folder,
//! trashing and untrashing it, copying it, handing it to another owner and
//! restoring an earlier revision as a new one.
//!
//! [`DriveClient::check_held_write`] asks whether a held write would reach
//! its hold, before its owner is asked about it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{
    ContextId, DocumentFolderId, DocumentId, DocumentRevisionId, UserId,
};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::client::{
    CopyDocumentRequest, DriveCreated, DriveDocument, DriveFolder, EditRequest, FolderInherit,
    FolderInheritRequest, MoveTarget, TransferRequest, UpdateDocumentRequest, UpdateFolderRequest,
};
use systemprompt_models::sessions::DriveWrite;

use super::DriveClient;
use super::types::EditOutcome;
use crate::error::DriveError;
use crate::http::Call;

const UPDATE: &str = "PATCH /api/v1/documents/{id}";
const TRASH: &str = "DELETE /api/v1/documents/{id}";
const UNTRASH: &str = "POST /api/v1/documents/{id}/untrash";
const COPY: &str = "POST /api/v1/documents/{id}/copy";
const TRANSFER: &str = "POST /api/v1/documents/{id}/transfer";
const CHECK_HELD: &str = "POST /api/v1/documents/held-writes/check";
const UPDATE_FOLDER: &str = "PATCH /api/v1/document-folders/{id}";
const FOLDER_INHERIT: &str = "PUT /api/v1/document-folders/{id}/inherit";

impl DriveClient {
    pub async fn rename(&self, id: &DocumentId, name: &str) -> Result<DriveDocument, DriveError> {
        self.update(
            id,
            &UpdateDocumentRequest {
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
            &UpdateDocumentRequest {
                name: None,
                folder_id: Some(MoveTarget::of(folder)),
            },
        )
        .await
    }

    async fn update(
        &self,
        id: &DocumentId,
        body: &UpdateDocumentRequest<'_>,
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
            &UpdateFolderRequest {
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
            &UpdateFolderRequest {
                name: None,
                parent_id: Some(MoveTarget::of(parent)),
            },
        )
        .await
    }

    async fn update_folder(
        &self,
        id: &DocumentFolderId,
        body: &UpdateFolderRequest<'_>,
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

    pub async fn check_held_write(&self, write: &DriveWrite) -> Result<(), DriveError> {
        let url = self.url(ApiPaths::DOCUMENTS, &["held-writes", "check"])?;
        let call = Call::new(Method::POST, url, CHECK_HELD).json(write)?;
        self.answer(call, &[204]).await.map(drop)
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
            .json(&CopyDocumentRequest {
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
        .json(&TransferRequest { transfer_to: to })?;
        self.json(call, &[200]).await
    }

    pub async fn restore(
        &self,
        id: &DocumentId,
        revision: &DocumentRevisionId,
        head: Option<&DocumentRevisionId>,
        context_id: Option<&ContextId>,
    ) -> Result<EditOutcome, DriveError> {
        self.edit(id, &EditRequest::restore(revision, head), context_id)
            .await
    }
}
