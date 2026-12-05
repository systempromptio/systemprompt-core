//! The access a remote role's held Drive write needs, judged before its
//! owner's allow is spent.
//!
//! [`DocumentService::check_drive_write`] asks the decision each write asks
//! when it runs: `probe` takes the path of `authorize` (grant resolution,
//! the agent cap and hard rules, the authorization hook) without its audit
//! record, for the target and action the write authorizes, and a move also
//! asks the agent move rules. A write the access rules or the agent policy
//! refuse is refused with that refusal before the allow is used, and a
//! document the caller cannot read is not found, as it is to a read. The
//! check only refuses: a write it passes still runs its own checks, which
//! decide.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DocumentFolderId, DocumentId, TraceId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::DocumentAction;
use systemprompt_models::sessions::DriveWrite;

use super::DocumentService;
use crate::documents::access::{AccessTarget, MoveTarget};
use crate::documents::error::DocumentsError;
use crate::documents::models::Document;

impl DocumentService {
    pub async fn check_drive_write(
        &self,
        who: &AuthenticatedUser,
        write: &DriveWrite,
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        match write {
            DriveWrite::Trash { document_id } => self
                .probe_document(who, document_id, DocumentAction::Delete, trace)
                .await
                .map(drop),
            DriveWrite::Rename { document_id, .. } => self
                .probe_document(who, document_id, DocumentAction::Edit, trace)
                .await
                .map(drop),
            DriveWrite::Comment { document_id, .. }
            | DriveWrite::ProposeEdit { document_id, .. } => self
                .probe_document(who, document_id, DocumentAction::Comment, trace)
                .await
                .map(drop),
            DriveWrite::Create { folder_id, .. } => {
                self.probe_create(who, folder_id.as_ref(), trace).await
            },
            DriveWrite::Move {
                document_id,
                folder_id,
            } => {
                let current = self
                    .probe_document(who, document_id, DocumentAction::Own, trace)
                    .await?;
                self.probe_create(who, folder_id.as_ref(), trace).await?;
                self.access
                    .check_move(who, MoveTarget::Document(&current), folder_id.as_ref())
                    .await
                    .map(drop)
            },
        }
    }

    async fn probe_document(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        action: DocumentAction,
        trace: &TraceId,
    ) -> Result<Document, DocumentsError> {
        self.access
            .probe(who, AccessTarget::Document(document.clone()), action, trace)
            .await?
            .document
            .ok_or_else(|| DocumentsError::not_found("document", document))
    }

    async fn probe_create(
        &self,
        who: &AuthenticatedUser,
        folder: Option<&DocumentFolderId>,
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        self.access
            .probe(
                who,
                AccessTarget::Folder(folder.cloned()),
                DocumentAction::Create,
                trace,
            )
            .await
            .map(drop)
    }
}
