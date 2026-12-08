//! A document's proposals: the listing, one proposal with the blocks it
//! changes, and accepting or rejecting it, each answered once with what the
//! instance recorded. A reject may carry a note; an accept sends none.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{
    DocumentId, DocumentNodeId, DocumentProposalId, DocumentRevisionId,
};
use systemprompt_models::documents::client::{
    DriveProposal, DriveProposalChange, DriveProposalDetail, DriveReviewed, DriveRevision,
    ProposalChangeKind,
};

use super::Documents;
use crate::error::MobileError;
use crate::features;

#[uniffi::remote(Record)]
pub struct DriveProposal {
    pub id: DocumentProposalId,
    pub document_id: DocumentId,
    pub base_revision_id: DocumentRevisionId,
    pub proposed_revision_id: DocumentRevisionId,
    pub proposer: String,
    pub actor_kind: String,
    pub status: String,
    pub message: Option<String>,
    pub reviewer: Option<String>,
    pub reviewed_at: Option<String>,
    pub note: Option<String>,
    pub landed_revision_id: Option<DocumentRevisionId>,
    pub created_at: String,
}

#[uniffi::remote(Enum)]
pub enum ProposalChangeKind {
    Added,
    Changed,
    Removed,
}

#[uniffi::remote(Record)]
pub struct DriveProposalChange {
    pub node: DocumentNodeId,
    pub kind: ProposalChangeKind,
    pub before: Option<String>,
    pub after: Option<String>,
}

#[uniffi::remote(Record)]
pub struct DriveProposalDetail {
    pub proposal: DriveProposal,
    pub lines: Vec<String>,
    pub changes: Vec<DriveProposalChange>,
}

#[uniffi::remote(Record)]
pub struct DriveReviewed {
    pub proposal: DriveProposal,
    pub revision: Option<DriveRevision>,
    pub rebased: bool,
}

#[uniffi::export]
impl Documents {
    pub async fn proposals(&self, id: DocumentId) -> Result<Vec<DriveProposal>, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            let listed = context.phone().list_document_proposals(&id).await;
            listed.map(|listed| listed.proposals)
        })
        .await
    }

    pub async fn proposal(
        &self,
        id: DocumentId,
        proposal: DocumentProposalId,
    ) -> Result<DriveProposalDetail, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context.phone().read_document_proposal(&id, &proposal).await
        })
        .await
    }

    pub async fn review_proposal(
        &self,
        id: DocumentId,
        proposal: DocumentProposalId,
        accept: bool,
        note: Option<String>,
    ) -> Result<DriveReviewed, MobileError> {
        features::call(self.context.clone(), move |context| async move {
            context
                .phone()
                .review_document_proposal(&id, &proposal, accept, note.as_deref())
                .await
        })
        .await
    }
}
