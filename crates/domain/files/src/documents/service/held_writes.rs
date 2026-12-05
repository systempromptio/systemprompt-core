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
//! decide. A refused check is decided once more on the auditing path
//! (`authorize`), so the authorization hook records a denial it makes exactly
//! as the write's own check did; a hard rule or cap refuses before the hook
//! is asked on either path.
//!
//! [`DocumentService::probe_drive_write`] is the same decision on the probe
//! path alone: it records nothing, changes nothing and answers the refusal
//! the write would get, for a role to learn before its owner is asked.
//!
//! `authorized_document` and `authorize_create` are `decide_document` and
//! `decide_create` under `Decision::Audited`, and a move's own check is
//! `move_decision`, so a held write is judged by the same code its write
//! runs.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DocumentFolderId, DocumentId, TraceId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::DocumentAction;
use systemprompt_models::sessions::DriveWrite;

use super::DocumentService;
use crate::documents::access::{AccessTarget, MoveTarget};
use crate::documents::agents::AgentCap;
use crate::documents::error::DocumentsError;
use crate::documents::models::Document;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Decision {
    Probe,
    Audited,
}

impl DocumentService {
    pub async fn check_drive_write(
        &self,
        who: &AuthenticatedUser,
        write: &DriveWrite,
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        let Err(refused) = self.decide_write(who, write, trace, Decision::Probe).await else {
            return Ok(());
        };
        self.decide_write(who, write, trace, Decision::Audited)
            .await
            .and(Err(refused))
    }

    pub async fn probe_drive_write(
        &self,
        who: &AuthenticatedUser,
        write: &DriveWrite,
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        self.decide_write(who, write, trace, Decision::Probe).await
    }

    async fn decide_write(
        &self,
        who: &AuthenticatedUser,
        write: &DriveWrite,
        trace: &TraceId,
        decision: Decision,
    ) -> Result<(), DocumentsError> {
        match write {
            DriveWrite::Trash { document_id } => self
                .decide_document(who, document_id, (DocumentAction::Delete, decision), trace)
                .await
                .map(drop),
            DriveWrite::Rename { document_id, .. } => self
                .decide_document(who, document_id, (DocumentAction::Edit, decision), trace)
                .await
                .map(drop),
            DriveWrite::Comment { document_id, .. }
            | DriveWrite::ProposeEdit { document_id, .. } => self
                .decide_document(who, document_id, (DocumentAction::Comment, decision), trace)
                .await
                .map(drop),
            DriveWrite::Create { folder_id, .. } => {
                self.decide_create(who, folder_id.as_ref(), decision, trace)
                    .await
            },
            DriveWrite::Move {
                document_id,
                folder_id,
            } => self
                .move_decision(who, document_id, folder_id.as_ref(), decision, trace)
                .await
                .map(drop),
        }
    }

    pub(super) async fn move_decision(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        folder: Option<&DocumentFolderId>,
        decision: Decision,
        trace: &TraceId,
    ) -> Result<(Document, Option<AgentCap>), DocumentsError> {
        let current = self
            .decide_document(who, document, (DocumentAction::Own, decision), trace)
            .await?;
        self.decide_create(who, folder, decision, trace).await?;
        let pin = self
            .access
            .check_move(who, MoveTarget::Document(&current), folder)
            .await?;
        Ok((current, pin))
    }

    pub(super) async fn decide_document(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        (action, decision): (DocumentAction, Decision),
        trace: &TraceId,
    ) -> Result<Document, DocumentsError> {
        let target = AccessTarget::Document(document.clone());
        let granted = match decision {
            Decision::Probe => self.access.probe(who, target, action, trace).await?,
            Decision::Audited => self.access.authorize(who, target, action, trace).await?,
        };
        granted
            .document
            .ok_or_else(|| DocumentsError::not_found("document", document))
    }

    pub(super) async fn decide_create(
        &self,
        who: &AuthenticatedUser,
        folder: Option<&DocumentFolderId>,
        decision: Decision,
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        let target = AccessTarget::Folder(folder.cloned());
        let action = DocumentAction::Create;
        match decision {
            Decision::Probe => self.access.probe(who, target, action, trace).await,
            Decision::Audited => self.access.authorize(who, target, action, trace).await,
        }
        .map(drop)
    }
}
