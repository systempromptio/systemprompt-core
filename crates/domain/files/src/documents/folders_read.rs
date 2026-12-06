//! The issuer of the `document-folder-ids` conferral.
//!
//! The files member provides [`DocumentFolderIdsIssuer`] sealed; the kernel
//! hands an `Arc<dyn DocumentFolderIds>` only to a member that declared the
//! row and was admitted with it, and never to a member that did not. The
//! handle answers two questions about the folder tree and returns ids only:
//! the live root folder an owner holds under a name, and a live folder's live
//! subtree, the folder itself first.
//!
//! Trust level: the handle reads with the instance's authority and makes no
//! access decision, so it can tell whether any user holds a root folder of a
//! given name. It is for member code acting for the instance (a job, a capture
//! filter) and must not answer a person's request.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use async_trait::async_trait;
use systemprompt_identifiers::{DocumentFolderId, UserId};
use systemprompt_models::document_folder_ids::{DocumentFolderIds, DocumentFolderIdsError};
use systemprompt_traits::{ConferralIssuer, MemberGrant, RepositoryError};

use super::repository::DocumentFolderRepository;

/// Issues each declaring member its folder-id read; see the module docs.
#[derive(Debug, Clone)]
pub struct DocumentFolderIdsIssuer {
    folders: DocumentFolderRepository,
}

impl DocumentFolderIdsIssuer {
    #[must_use]
    pub const fn new(folders: DocumentFolderRepository) -> Self {
        Self { folders }
    }
}

impl ConferralIssuer<dyn DocumentFolderIds> for DocumentFolderIdsIssuer {
    fn issue(&self, _grant: &MemberGrant) -> Arc<dyn DocumentFolderIds> {
        Arc::new(FolderIds {
            folders: self.folders.clone(),
        })
    }
}

#[derive(Debug)]
struct FolderIds {
    folders: DocumentFolderRepository,
}

fn failed(error: RepositoryError) -> DocumentFolderIdsError {
    DocumentFolderIdsError::Failed(Box::new(error))
}

#[async_trait]
impl DocumentFolderIds for FolderIds {
    async fn find_root(
        &self,
        owner: &UserId,
        name: &str,
    ) -> Result<Option<DocumentFolderId>, DocumentFolderIdsError> {
        self.folders.find_root_id(owner, name).await.map_err(failed)
    }

    async fn list_subtree(
        &self,
        folder: &DocumentFolderId,
    ) -> Result<Vec<DocumentFolderId>, DocumentFolderIdsError> {
        self.folders
            .subtree_folder_ids(folder)
            .await
            .map_err(failed)
    }
}
