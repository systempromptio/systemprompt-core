//! A document's and a folder's life: creating one, renaming and moving it,
//! trashing and restoring a document, copying it, handing it to another
//! owner, and deleting a folder.
//!
//! A move names the folder to put it in, or none for the top level.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{DocumentFolderId, DocumentId, UserId};
use systemprompt_models::ApiPaths;
use systemprompt_models::documents::client::{
    CopyDocumentRequest, CreateDocumentRequest, CreateFolderRequest, DriveCreated, DriveDocument,
    DriveFolder, MoveTarget, TransferRequest, UpdateDocumentRequest, UpdateFolderRequest,
};

use super::DOCUMENT_ID;
use crate::phone::{PhoneClient, PhoneResult};

const FOLDER_ID: &str = "folder_id";

impl PhoneClient {
    pub async fn create_document(
        &self,
        request: &CreateDocumentRequest,
    ) -> PhoneResult<DriveCreated> {
        let url = self.url(ApiPaths::DOCUMENTS, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn create_document_folder(
        &self,
        request: &CreateFolderRequest,
    ) -> PhoneResult<DriveFolder> {
        let url = self.url(ApiPaths::DOCUMENT_FOLDERS, &[])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn rename_document(&self, id: &DocumentId, name: &str) -> PhoneResult<DriveDocument> {
        self.update_document(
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
    ) -> PhoneResult<DriveDocument> {
        self.update_document(
            id,
            &UpdateDocumentRequest {
                name: None,
                folder_id: Some(MoveTarget::of(folder)),
            },
        )
        .await
    }

    async fn update_document(
        &self,
        id: &DocumentId,
        request: &UpdateDocumentRequest<'_>,
    ) -> PhoneResult<DriveDocument> {
        let url = self.url(ApiPaths::DOCUMENT_ROUTE, &[(DOCUMENT_ID, id.as_str())])?;
        self.call(self.request(Method::PATCH, url).json(request))
            .await
    }

    pub async fn rename_document_folder(
        &self,
        id: &DocumentFolderId,
        name: &str,
    ) -> PhoneResult<DriveFolder> {
        self.update_document_folder(
            id,
            &UpdateFolderRequest {
                name: Some(name),
                parent_id: None,
            },
        )
        .await
    }

    pub async fn move_document_folder(
        &self,
        id: &DocumentFolderId,
        parent: Option<&DocumentFolderId>,
    ) -> PhoneResult<DriveFolder> {
        self.update_document_folder(
            id,
            &UpdateFolderRequest {
                name: None,
                parent_id: Some(MoveTarget::of(parent)),
            },
        )
        .await
    }

    async fn update_document_folder(
        &self,
        id: &DocumentFolderId,
        request: &UpdateFolderRequest<'_>,
    ) -> PhoneResult<DriveFolder> {
        let url = self.url(ApiPaths::DOCUMENT_FOLDER_ROUTE, &[(FOLDER_ID, id.as_str())])?;
        self.call(self.request(Method::PATCH, url).json(request))
            .await
    }

    pub async fn delete_document_folder(&self, id: &DocumentFolderId) -> PhoneResult<()> {
        let url = self.url(ApiPaths::DOCUMENT_FOLDER_ROUTE, &[(FOLDER_ID, id.as_str())])?;
        self.call_empty(self.request(Method::DELETE, url)).await
    }

    pub async fn trash_document(&self, id: &DocumentId) -> PhoneResult<()> {
        let url = self.url(ApiPaths::DOCUMENT_ROUTE, &[(DOCUMENT_ID, id.as_str())])?;
        self.call_empty(self.request(Method::DELETE, url)).await
    }

    pub async fn untrash_document(&self, id: &DocumentId) -> PhoneResult<DriveDocument> {
        let url = self.url(
            ApiPaths::DOCUMENT_UNTRASH_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(self.request(Method::POST, url)).await
    }

    pub async fn copy_document(
        &self,
        id: &DocumentId,
        request: &CopyDocumentRequest<'_>,
    ) -> PhoneResult<DriveCreated> {
        let url = self.url(ApiPaths::DOCUMENT_COPY_ROUTE, &[(DOCUMENT_ID, id.as_str())])?;
        self.call(self.request(Method::POST, url).json(request))
            .await
    }

    pub async fn transfer_document(
        &self,
        id: &DocumentId,
        to: &UserId,
    ) -> PhoneResult<DriveDocument> {
        let url = self.url(
            ApiPaths::DOCUMENT_TRANSFER_ROUTE,
            &[(DOCUMENT_ID, id.as_str())],
        )?;
        self.call(
            self.request(Method::POST, url)
                .json(&TransferRequest { transfer_to: to }),
        )
        .await
    }
}
