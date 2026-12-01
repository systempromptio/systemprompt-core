//! A document's proposals: the listing, one proposal with the blocks it
//! changes, and accepting or rejecting it as the signed-in person.
//!
//! A reject may carry a note; an accept sends none.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::{DocumentId, DocumentProposalId};
use systemprompt_models::documents::client::{
    DriveProposalDetail, DriveProposals, DriveReviewed, ReviewNote,
};

use crate::phone::{PhoneClient, PhoneResult};

const DOCUMENT_ID: &str = "document_id";
const PROPOSAL_ID: &str = "proposal_id";
const DOCUMENT_PROPOSALS_ROUTE: &str = "/api/v1/documents/{document_id}/proposals";
const DOCUMENT_PROPOSAL_ROUTE: &str = "/api/v1/documents/{document_id}/proposals/{proposal_id}";
const DOCUMENT_PROPOSAL_ACCEPT_ROUTE: &str =
    "/api/v1/documents/{document_id}/proposals/{proposal_id}/accept";
const DOCUMENT_PROPOSAL_REJECT_ROUTE: &str =
    "/api/v1/documents/{document_id}/proposals/{proposal_id}/reject";

impl PhoneClient {
    pub async fn list_document_proposals(&self, id: &DocumentId) -> PhoneResult<DriveProposals> {
        let url = self.url(DOCUMENT_PROPOSALS_ROUTE, &[(DOCUMENT_ID, id.as_str())])?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn read_document_proposal(
        &self,
        id: &DocumentId,
        proposal: &DocumentProposalId,
    ) -> PhoneResult<DriveProposalDetail> {
        let url = self.url(
            DOCUMENT_PROPOSAL_ROUTE,
            &[(DOCUMENT_ID, id.as_str()), (PROPOSAL_ID, proposal.as_str())],
        )?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn review_document_proposal(
        &self,
        id: &DocumentId,
        proposal: &DocumentProposalId,
        accept: bool,
        note: Option<&str>,
    ) -> PhoneResult<DriveReviewed> {
        let (route, note) = if accept {
            (DOCUMENT_PROPOSAL_ACCEPT_ROUTE, ReviewNote::default())
        } else {
            (
                DOCUMENT_PROPOSAL_REJECT_ROUTE,
                ReviewNote {
                    note: note.map(str::to_owned),
                },
            )
        };
        let url = self.url(
            route,
            &[(DOCUMENT_ID, id.as_str()), (PROPOSAL_ID, proposal.as_str())],
        )?;
        self.call(self.request(Method::POST, url).json(&note)).await
    }
}
