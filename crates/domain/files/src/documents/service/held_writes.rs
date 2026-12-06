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
//! decide. A check the authorization hook refuses is decided once more on
//! the auditing path (`authorize`), so the hook records a denial it makes
//! exactly as the write's own check did. An agent refusal (a hard rule, a
//! cap or a refused move) comes before the hook on either path and is
//! answered from the probe alone: the check records nothing for it.
//! [`DocumentService::admit_drive_write`] is the same decision for the real
//! write, refused before it runs: an agent refusal is decided once more on
//! the auditing path, so it records the one hard-rule deny decision the write
//! would, and the probe's refusal is returned.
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
use crate::documents::access::{AccessTarget, MoveTarget, RefusalAudit};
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
        self.judge_drive_write(who, write, trace, false).await
    }

    pub async fn admit_drive_write(
        &self,
        who: &AuthenticatedUser,
        write: &DriveWrite,
        trace: &TraceId,
    ) -> Result<(), DocumentsError> {
        self.judge_drive_write(who, write, trace, true).await
    }

    async fn judge_drive_write(
        &self,
        who: &AuthenticatedUser,
        write: &DriveWrite,
        trace: &TraceId,
        record_agent: bool,
    ) -> Result<(), DocumentsError> {
        let Err(refused) = self.decide_write(who, write, trace, Decision::Probe).await else {
            return Ok(());
        };
        if !record_agent && matches!(refused, DocumentsError::Agent(_)) {
            return Err(refused);
        }
        self.decide_write(who, write, trace, Decision::Audited)
            .await
            .and(Err(refused))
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
                .move_decision(who, document_id, (folder_id.as_ref(), decision), trace)
                .await
                .map(drop),
        }
    }

    pub(super) async fn move_decision(
        &self,
        who: &AuthenticatedUser,
        document: &DocumentId,
        (folder, decision): (Option<&DocumentFolderId>, Decision),
        trace: &TraceId,
    ) -> Result<(Document, Option<AgentCap>), DocumentsError> {
        let current = self
            .decide_document(who, document, (DocumentAction::Own, decision), trace)
            .await?;
        self.decide_create(who, folder, decision, trace).await?;
        let audit = match decision {
            Decision::Probe => RefusalAudit::Skip,
            Decision::Audited => RefusalAudit::Record(trace),
        };
        let pin = self
            .access
            .check_move(who, MoveTarget::Document(&current), (folder, audit))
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
