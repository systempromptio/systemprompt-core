//! Managing the Drive: a folder or a document made, a file brought in,
//! renamed, moved, trashed and restored, copied and handed to another owner.
//!
//! Each call answers what the instance recorded; a refusal is
//! `MobileError::Faulted` with the instance's reason. A move names the folder
//! to put it in, or none for the top level. An upload may name the
//! conversation it was kept from; the instance attributes the document to it,
//! so it is listed in that conversation's scope. An upload given a
//! listener tells it the bytes stored after each part.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_client::DocumentImport;
use systemprompt_identifiers::{ContextId, DocumentFolderId, DocumentId, UserId};
use systemprompt_models::documents::client::{
    CopyDocumentRequest, CreateDocumentRequest, CreateFolderRequest, DriveCreated, DriveDocument,
    DriveFolder,
};

use super::{Documents, UploadProgressListener};
use crate::error::MobileError;
use crate::features;

/// A file brought into the Drive: its name, media type and bytes, the folder
/// to put it in (none for the top level) and the conversation it was kept
/// from (none outside one).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DocumentUpload {
    pub name: String,
    pub mime: String,
    pub content: Vec<u8>,
    pub folder: Option<DocumentFolderId>,
    pub conversation: Option<ContextId>,
}

#[uniffi::export]
impl Documents {
    pub async fn create_folder(
        &self,
        name: String,
        parent: Option<DocumentFolderId>,
    ) -> Result<DriveFolder, MobileError> {
        let request = CreateFolderRequest {
            name,
            parent_id: parent,
        };
        features::call(self.context.clone(), move |context| async move {
            context.phone().create_document_folder(&request).await
        })
        .await
    }

    pub async fn create_document(
        &self,
        template_id: String,
        name: String,
        folder: Option<DocumentFolderId>,
    ) -> Result<DriveCreated, MobileError> {
        let request = CreateDocumentRequest {
            template_id,
            name,
            folder_id: folder,
        };
        features::call(self.context.clone(), move |context| async move {
            context.phone().create_document(&request).await
        })
        .await
    }

    pub async fn upload(
        &self,
        file: DocumentUpload,
        progress: Option<Arc<dyn UploadProgressListener>>,
    ) -> Result<DriveCreated, MobileError> {
        let total = u64::try_from(file.content.len()).unwrap_or(u64::MAX);
        features::call(self.context.clone(), move |context| async move {
            let file = DocumentImport {
                name: &file.name,
                mime: &file.mime,
                content: &file.content,
                folder: file.folder.as_ref(),
                context: file.conversation.as_ref(),
            };
            context
                .phone()
                .import_document(&file, |stored| {
                    if let Some(listener) = &progress {
                        listener.sent(stored, total);
                    }
                })
                .await
        })
        .await
    }

    pub async fn rename(&self, id: DocumentId, name: String) -> Result<DriveDocument, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().rename_document(&id, &name).await
        })
        .await
    }

    pub async fn move_to(
        &self,
        id: DocumentId,
        folder: Option<DocumentFolderId>,
    ) -> Result<DriveDocument, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().move_document(&id, folder.as_ref()).await
        })
        .await
    }

    pub async fn rename_folder(
        &self,
        id: DocumentFolderId,
        name: String,
    ) -> Result<DriveFolder, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().rename_document_folder(&id, &name).await
        })
        .await
    }

    pub async fn move_folder(
        &self,
        id: DocumentFolderId,
        parent: Option<DocumentFolderId>,
    ) -> Result<DriveFolder, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .move_document_folder(&id, parent.as_ref())
                .await
        })
        .await
    }

    pub async fn delete_folder(&self, id: DocumentFolderId) -> Result<(), MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().delete_document_folder(&id).await
        })
        .await
    }

    pub async fn trash(&self, id: DocumentId) -> Result<(), MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().trash_document(&id).await
        })
        .await
    }

    pub async fn restore(&self, id: DocumentId) -> Result<DriveDocument, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().untrash_document(&id).await
        })
        .await
    }

    pub async fn copy(
        &self,
        id: DocumentId,
        name: Option<String>,
        folder: Option<DocumentFolderId>,
    ) -> Result<DriveCreated, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            let request = CopyDocumentRequest {
                name: name.as_deref(),
                folder_id: folder.as_ref(),
            };
            context.phone().copy_document(&id, &request).await
        })
        .await
    }

    pub async fn transfer(&self, id: DocumentId, to: UserId) -> Result<DriveDocument, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().transfer_document(&id, &to).await
        })
        .await
    }
}
