//! [`DocumentProposals`]: one document's proposals, one of them opened for
//! review as tracked changes, and accepting or rejecting it.
//!
//! A decision is sent once while it is in flight (`deciding`); the
//! instance's answer replaces the proposal in the list and closes its review,
//! and a decision that fails is `decide_fault`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{DocumentId, DocumentProposalId};
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::documents::client::DriveProposal;

use super::review::ProposalReview;
use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

/// A decision on one proposal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProposalDecision {
    Accept,
    Reject { note: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentProposalsState {
    pub phase: Phase,
    pub document_id: DocumentId,
    pub proposals: Vec<DriveProposal>,
    pub review: Option<ProposalReview>,
    pub review_fault: Option<Fault>,
    pub deciding: Option<DocumentProposalId>,
    pub decide_fault: Option<Fault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentProposalsAction {
    Refresh,
    Review(DocumentProposalId),
    CloseReview,
    Decide {
        proposal: DocumentProposalId,
        decision: ProposalDecision,
    },
}

#[derive(Debug, Clone)]
pub struct DocumentProposals {
    cell: StateCell<DocumentProposalsState>,
    context: ClientContext,
}

impl DocumentProposals {
    pub fn new(context: &ClientContext, document_id: DocumentId) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Documents)?;
        Ok(Self {
            cell: StateCell::new(DocumentProposalsState {
                phase: Phase::Loading,
                document_id,
                proposals: Vec::new(),
                review: None,
                review_fault: None,
                deciding: None,
                decide_fault: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> DocumentProposalsState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<DocumentProposalsState> {
        &self.cell
    }

    pub(super) const fn context(&self) -> &ClientContext {
        &self.context
    }

    pub async fn act(&self, action: DocumentProposalsAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            DocumentProposalsAction::Refresh => self.refresh().await,
            DocumentProposalsAction::Review(proposal) => self.review(&proposal).await,
            DocumentProposalsAction::CloseReview => self.cell.update(|state| {
                state.review = None;
                state.review_fault = None;
            }),
            DocumentProposalsAction::Decide { proposal, decision } => {
                self.decide(proposal, decision).await;
            },
        }
    }

    async fn refresh(&self) {
        let id = self.state().document_id;
        match self.context.phone().list_document_proposals(&id).await {
            Ok(listing) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    state.phase = Phase::loaded(!listing.proposals.is_empty());
                    state.proposals = listing.proposals;
                    state.refreshed_at = Some(now);
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }

    async fn review(&self, proposal: &DocumentProposalId) {
        let id = self.state().document_id;
        match self
            .context
            .phone()
            .read_document_proposal(&id, proposal)
            .await
        {
            Ok(detail) => self.cell.update(|state| {
                state.review = Some(ProposalReview::of(detail));
                state.review_fault = None;
            }),
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| state.review_fault = Some(fault));
            },
        }
    }

    async fn decide(&self, proposal: DocumentProposalId, decision: ProposalDecision) {
        let mut send = false;
        self.cell.update(|state| {
            if state.deciding.is_none() {
                state.deciding = Some(proposal.clone());
                state.decide_fault = None;
                send = true;
            }
        });
        if !send {
            return;
        }
        let id = self.state().document_id;
        let (accept, note) = match &decision {
            ProposalDecision::Accept => (true, None),
            ProposalDecision::Reject { note } => (false, note.as_deref()),
        };
        let answer = self
            .context
            .phone()
            .review_document_proposal(&id, &proposal, accept, note)
            .await
            .map_err(|error| self.context.fault(&error));
        self.cell.update(|state| {
            state.deciding = None;
            match answer {
                Ok(reviewed) => {
                    if state
                        .review
                        .as_ref()
                        .is_some_and(|review| review.proposal.id == reviewed.proposal.id)
                    {
                        state.review = None;
                    }
                    if let Some(held) = state
                        .proposals
                        .iter_mut()
                        .find(|held| held.id == reviewed.proposal.id)
                    {
                        *held = reviewed.proposal;
                    }
                },
                Err(fault) => state.decide_fault = Some(fault),
            }
        });
    }
}
