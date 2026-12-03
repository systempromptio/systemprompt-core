//! Breaking a folder's grant inheritance: a folder whose `inherit_grants`
//! is false takes no grant from the folders above it, for itself and for
//! everything below it. Changing it needs `share` on the folder, the level
//! that manages its grants; reading it needs `view`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DocumentFolderId, TraceId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::DocumentAction;

use super::DocumentService;
use crate::documents::access::AccessTarget;
use crate::documents::error::DocumentsError;

impl DocumentService {
    pub async fn folder_inherit(
        &self,
        who: &AuthenticatedUser,
        folder: &DocumentFolderId,
        trace: &TraceId,
    ) -> Result<bool, DocumentsError> {
        self.access
            .authorize(
                who,
                AccessTarget::Folder(Some(folder.clone())),
                DocumentAction::View,
                trace,
            )
            .await?;
        self.repos
            .folders
            .find_inherit_grants(folder)
            .await?
            .ok_or_else(|| DocumentsError::not_found("folder", folder))
    }

    pub async fn set_folder_inherit(
        &self,
        who: &AuthenticatedUser,
        folder: &DocumentFolderId,
        inherit: bool,
        trace: &TraceId,
    ) -> Result<bool, DocumentsError> {
        self.access
            .authorize(
                who,
                AccessTarget::Folder(Some(folder.clone())),
                DocumentAction::Share,
                trace,
            )
            .await?;
        if !self
            .repos
            .folders
            .set_inherit_grants(folder, inherit)
            .await?
        {
            return Err(DocumentsError::not_found("folder", folder));
        }
        tracing::info!(
            user_id = %who.id,
            folder_id = %folder,
            inherit_grants = inherit,
            "Folder grant inheritance changed"
        );
        Ok(inherit)
    }
}
