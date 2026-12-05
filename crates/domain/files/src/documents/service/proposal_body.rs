//! Proposals carrying a whole body rather than edit ops: a revision written
//! off the head chain on a given base, for a reviewer to accept or reject.
//! Node ids carry forward from the base as they do for a byte commit, and a
//! newer proposal from the same proposer supersedes the open one. Every
//! proposal, whether from ops or a body, is stored by `record_proposal`,
//! which supersedes the proposer's open proposal, inserts the new one and
//! records its `document.proposal.opened` notification in one transaction.
//! Both callers resolve the recipients before they prepare or land the
//! proposed revision, so a directory failure writes nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{DocumentId, DocumentRevisionId, TraceId, UserId};
use systemprompt_models::auth::AuthenticatedUser;
use systemprompt_models::documents::{DocumentAction, ProposalStatus};
use systemprompt_traits::RepositoryError;

use super::apply::AppliedOps;
use super::landing::{LandResult, Placement};
use super::prepare::{Applied, Draft};
use super::proposal_notice::ProposalNotice;
use super::{Author, CommentPolicy, DocumentService, Proposed};
use crate::documents::error::DocumentsError;
use crate::documents::model::Media;
use crate::documents::models::{Document, DocumentProposal, NewProposal, ProposalReview};
use crate::documents::nodes::CarryHints;
use crate::documents::repository::DocumentProposalRepository;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposeBodyRequest {
    pub document_id: DocumentId,
    pub base_revision: DocumentRevisionId,
    pub bytes: Vec<u8>,
    pub author: Author,
    pub message: Option<String>,
    pub media: Media,
}

impl DocumentService {
    pub async fn propose_body(
        &self,
        who: &AuthenticatedUser,
        request: ProposeBodyRequest,
        trace: &TraceId,
    ) -> Result<Proposed, DocumentsError> {
        let document = self
            .authorized_document(who, &request.document_id, DocumentAction::Comment, trace)
            .await?;
        let base = self
            .resolve_revision(&document, Some(&request.base_revision))
            .await?;
        let recipients = self.proposal_recipients(&document, &who.id).await?;
        let (projected, _) = self.projected_with_bytes(&document, &base).await?;
        let ProposeBodyRequest {
            bytes,
            author,
            message,
            media,
            ..
        } = request;
        let prepared = self
            .prepare(
                who,
                &document,
                Draft {
                    applied: Applied {
                        ops: AppliedOps {
                            bytes,
                            hints: CarryHints::default(),
                        },
                        previous: Some(projected.ids),
                        merged: false,
                        edit_ops: None,
                    },
                    parent: Some(base.id.clone()),
                    message: message.clone(),
                    author: &author,
                    vouched: &super::media_admission::vouched_by(&media),
                },
            )
            .await?;
        let revision = match self
            .land(
                &document,
                prepared,
                Placement::proposal(&CommentPolicy::default()),
            )
            .await?
        {
            LandResult::Landed(stored) => stored.revision,
            LandResult::HeadMoved | LandResult::Claimed(_) => {
                return Err(DocumentsError::not_found("proposed revision", &document.id));
            },
        };
        let (proposal, superseded) = self
            .record_proposal(
                who,
                &document,
                NewProposal {
                    document_id: document.id.clone(),
                    base_revision_id: base.id,
                    proposed_revision_id: revision.id.clone(),
                    proposer_user_id: who.id.clone(),
                    actor_kind: author.actor_kind,
                    origin: author.origin.clone(),
                    message,
                },
                &recipients,
            )
            .await?;
        Ok(Proposed {
            proposal,
            revision,
            superseded,
        })
    }

    pub(super) async fn record_proposal(
        &self,
        who: &AuthenticatedUser,
        document: &Document,
        proposal: NewProposal,
        recipients: &[UserId],
    ) -> Result<(DocumentProposal, Vec<DocumentProposal>), DocumentsError> {
        let mut tx = self.repos.documents.begin().await?;
        let superseded = DocumentProposalRepository::close_open(
            &mut tx,
            &document.id,
            Some(&proposal.proposer_user_id),
            &ProposalReview {
                status: ProposalStatus::Superseded,
                reviewer_user_id: None,
                note: None,
                landed_revision_id: None,
            },
        )
        .await?;
        let proposal = DocumentProposalRepository::insert(&mut tx, proposal).await?;
        self.record_proposal_opened(
            &mut tx,
            ProposalNotice {
                who,
                document,
                proposal: &proposal,
                recipients,
            },
        )
        .await?;
        tx.commit().await.map_err(RepositoryError::from)?;
        for closed in &superseded {
            self.announce_proposal(document, closed).await;
        }
        self.announce_proposal(document, &proposal).await;
        Ok((proposal, superseded))
    }
}
