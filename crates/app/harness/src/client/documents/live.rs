//! Keeping [`DocumentProposals`] current from the document's live channel.
//!
//! [`DocumentProposals::follow`] opens the channel and refreshes the list
//! whenever a proposal of the document opens, lands, is rejected or is
//! superseded, and refreshes an open review of that proposal. Dropping the
//! returned task stops following; a channel that ends stops it too.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentProposalId;
use systemprompt_models::documents::client::DocumentLiveEvent;
use systemprompt_traits::OwnedTask;

use super::proposals::{DocumentProposals, DocumentProposalsAction};

impl DocumentProposals {
    #[must_use = "dropping the task stops following the document"]
    pub fn follow(&self) -> OwnedTask<()> {
        let proposals = self.clone();
        OwnedTask::spawn("documents-proposals-live", async move {
            proposals.follow_live().await;
        })
    }

    async fn follow_live(&self) {
        let id = self.state().document_id;
        let mut live = match self.context().phone().follow_document(&id).await {
            Ok(live) => live,
            Err(error) => {
                tracing::debug!(error = %error, "the document's live channel did not open");
                return;
            },
        };
        while let Some(event) = live.next().await {
            if !event.touches_proposals() || event.document_id() != Some(&id) {
                continue;
            }
            self.act(DocumentProposalsAction::Refresh).await;
            if let Some(proposal) = reviewed(&event, self) {
                self.act(DocumentProposalsAction::Review(proposal)).await;
            }
        }
    }
}

fn reviewed(
    event: &DocumentLiveEvent,
    proposals: &DocumentProposals,
) -> Option<DocumentProposalId> {
    let open = proposals.state().review?.proposal.id;
    let touched = match event {
        DocumentLiveEvent::ProposalOpened { proposal_id, .. }
        | DocumentLiveEvent::ProposalAccepted { proposal_id, .. }
        | DocumentLiveEvent::ProposalRejected { proposal_id, .. }
        | DocumentLiveEvent::ProposalSuperseded { proposal_id, .. } => proposal_id,
        DocumentLiveEvent::RevisionCreated { .. }
        | DocumentLiveEvent::CommentCreated { .. }
        | DocumentLiveEvent::CommentResolved { .. }
        | DocumentLiveEvent::Shared { .. }
        | DocumentLiveEvent::AccessRequested { .. }
        | DocumentLiveEvent::Other => return None,
    };
    (*touched == open).then_some(open)
}
