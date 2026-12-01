//! Reviewing a proposal: reading one with the blocks it changes, and
//! accepting or rejecting it as the signed-in person.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{DocumentId, DocumentProposalId};
use systemprompt_models::documents::client::{DriveProposalDetail, DriveReviewed, ReviewNote};

use super::{DriveClient, READ_BODY};
use crate::error::DriveError;
use crate::http::Call;

const PROPOSAL: &str = "GET /api/v1/documents/{id}/proposals/{pid}";
const ACCEPT: &str = "POST /api/v1/documents/{id}/proposals/{pid}/accept";
const REJECT: &str = "POST /api/v1/documents/{id}/proposals/{pid}/reject";

impl DriveClient {
    pub async fn proposal(
        &self,
        id: &DocumentId,
        proposal: &DocumentProposalId,
    ) -> Result<DriveProposalDetail, DriveError> {
        let proposal = proposal.to_string();
        let url = self.document_url(id, &["proposals", proposal.as_str()])?;
        let call = Call::new(Method::GET, url, PROPOSAL)
            .limits(crate::http::DEFAULT_TIMEOUT, READ_BODY);
        self.json(call, &[200]).await
    }

    pub async fn accept_proposal(
        &self,
        id: &DocumentId,
        proposal: &DocumentProposalId,
    ) -> Result<DriveReviewed, DriveError> {
        self.review(id, proposal, ("accept", ACCEPT), ReviewNote::default())
            .await
    }

    pub async fn reject_proposal(
        &self,
        id: &DocumentId,
        proposal: &DocumentProposalId,
        note: Option<&str>,
    ) -> Result<DriveReviewed, DriveError> {
        let note = ReviewNote {
            note: note.map(str::to_owned),
        };
        self.review(id, proposal, ("reject", REJECT), note).await
    }

    async fn review(
        &self,
        id: &DocumentId,
        proposal: &DocumentProposalId,
        (verb, endpoint): (&str, &'static str),
        note: ReviewNote,
    ) -> Result<DriveReviewed, DriveError> {
        let proposal = proposal.to_string();
        let url = self.document_url(id, &["proposals", proposal.as_str(), verb])?;
        let call = Call::new(Method::POST, url, endpoint).json(&note)?;
        self.json(call, &[200]).await
    }
}
