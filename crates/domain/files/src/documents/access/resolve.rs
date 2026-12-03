//! Grant resolution: the level a user holds on a target before the hook is
//! asked. The folder chain it resolves through is nearest-first: the
//! target's folder (or the folder itself), then each folder above it. The
//! grants that count stop at the nearest folder in that chain whose
//! `inherit_grants` is false; the authz hook still sees the whole chain.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentId;
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{AccessLevel, DocumentAction};

use super::service::{AccessTarget, DocumentAccessService, Resolved, no_document};
use crate::documents::error::DocumentsError;
use crate::documents::models::SubjectPairs;

pub(super) fn granted_ceiling(level: AccessLevel) -> AccessLevel {
    level.min(AccessLevel::Share)
}

impl DocumentAccessService {
    pub(super) async fn resolve(
        &self,
        who: &AuthenticatedUser,
        target: &AccessTarget,
        action: DocumentAction,
        pairs: &SubjectPairs,
    ) -> Result<Resolved, DocumentsError> {
        match target {
            AccessTarget::Document(id) | AccessTarget::Trashed(id) => {
                let trashed = matches!(target, AccessTarget::Trashed(_));
                let document = self
                    .documents
                    .find_including_trashed(id)
                    .await?
                    .ok_or_else(|| DocumentsError::not_found("document", id))?;
                let mut chain = Vec::new();
                if let Some(folder) = &document.folder_id {
                    chain.push(folder.clone());
                    chain.extend(self.folders.ancestors(folder).await?.into_iter().rev());
                }
                let level = if document.owner_user_id == who.id {
                    Some(AccessLevel::Own)
                } else {
                    let grant_chain = match &document.folder_id {
                        Some(folder) => self.folders.grant_chain(folder).await?,
                        None => Vec::new(),
                    };
                    self.grants
                        .effective_level(id, &grant_chain, pairs)
                        .await?
                        .map(granted_ceiling)
                };
                trash_state(document.trashed_at.is_some(), trashed, level.is_some(), id)?;
                Ok(Resolved {
                    level,
                    nearest_folder: document.folder_id.clone(),
                    document: Some(document),
                    folder: None,
                    chain,
                })
            },
            AccessTarget::Folder(Some(id)) => {
                let folder = self
                    .folders
                    .find(id)
                    .await?
                    .filter(|f| f.trashed_at.is_none())
                    .ok_or_else(|| DocumentsError::not_found("folder", id))?;
                let mut chain = vec![folder.id.clone()];
                chain.extend(folder.ancestor_ids.iter().rev().cloned());
                let level = if folder.owner_user_id == who.id {
                    Some(AccessLevel::Own)
                } else {
                    let grant_chain = self.folders.grant_chain(&folder.id).await?;
                    self.grants
                        .effective_level(&no_document(), &grant_chain, pairs)
                        .await?
                        .map(granted_ceiling)
                };
                Ok(Resolved {
                    level,
                    nearest_folder: Some(folder.id.clone()),
                    document: None,
                    folder: Some(folder),
                    chain,
                })
            },
            AccessTarget::Folder(None) => Ok(Resolved {
                level: matches!(action, DocumentAction::Create | DocumentAction::View)
                    .then(|| action.required_level()),
                document: None,
                folder: None,
                nearest_folder: None,
                chain: Vec::new(),
            }),
        }
    }
}

fn trash_state(
    is_trashed: bool,
    trashed_target: bool,
    has_access: bool,
    id: &DocumentId,
) -> Result<(), DocumentsError> {
    match (is_trashed, trashed_target, has_access) {
        (true, false, true) => Err(DocumentsError::Trashed {
            document_id: id.clone(),
        }),
        (false, true, true) => Err(DocumentsError::not_found("trashed document", id)),
        (true, false, false) | (false, true, false) => {
            Err(DocumentsError::not_found("document", id))
        },
        _ => Ok(()),
    }
}
