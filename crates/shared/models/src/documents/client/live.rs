//! [`DocumentLiveEvent`]: what a working pane needs from a document's live
//! channel (`GET /api/v1/documents/{id}/live`).
//!
//! The channel is server-sent events named by [`DocumentEventName`]; each
//! frame's data is the event's JSON payload. Revisions and the proposal
//! transitions decode into their own variant; every other event, and a known
//! one whose payload does not decode, is `Other`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{DocumentId, DocumentProposalId, DocumentRevisionId};

use crate::documents::events::{
    DocumentEventName, DocumentProposalEvent, DocumentRevisionCreatedEvent,
};

/// One event of a document's live channel, as a working pane reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocumentLiveEvent {
    RevisionCreated {
        document_id: DocumentId,
        revision_id: DocumentRevisionId,
    },
    ProposalOpened {
        document_id: DocumentId,
        proposal_id: DocumentProposalId,
    },
    ProposalAccepted {
        document_id: DocumentId,
        proposal_id: DocumentProposalId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        landed_revision_id: Option<DocumentRevisionId>,
    },
    ProposalRejected {
        document_id: DocumentId,
        proposal_id: DocumentProposalId,
    },
    ProposalSuperseded {
        document_id: DocumentId,
        proposal_id: DocumentProposalId,
    },
    Other,
}

impl DocumentLiveEvent {
    #[must_use]
    pub fn decode(event: &str, data: &str) -> Self {
        match DocumentEventName::from_name(event) {
            Some(DocumentEventName::RevisionCreated) => {
                serde_json::from_str::<DocumentRevisionCreatedEvent>(data).map_or(
                    Self::Other,
                    |created| Self::RevisionCreated {
                        document_id: created.document_id,
                        revision_id: created.revision_id,
                    },
                )
            },
            Some(
                name @ (DocumentEventName::ProposalOpened
                | DocumentEventName::ProposalAccepted
                | DocumentEventName::ProposalRejected
                | DocumentEventName::ProposalSuperseded),
            ) => serde_json::from_str::<DocumentProposalEvent>(data)
                .map_or(Self::Other, |proposal| Self::proposal(name, proposal)),
            _ => Self::Other,
        }
    }

    fn proposal(name: DocumentEventName, event: DocumentProposalEvent) -> Self {
        let DocumentProposalEvent {
            document_id,
            proposal_id,
            landed_revision_id,
            ..
        } = event;
        match name {
            DocumentEventName::ProposalOpened => Self::ProposalOpened {
                document_id,
                proposal_id,
            },
            DocumentEventName::ProposalAccepted => Self::ProposalAccepted {
                document_id,
                proposal_id,
                landed_revision_id,
            },
            DocumentEventName::ProposalRejected => Self::ProposalRejected {
                document_id,
                proposal_id,
            },
            DocumentEventName::ProposalSuperseded => Self::ProposalSuperseded {
                document_id,
                proposal_id,
            },
            _ => Self::Other,
        }
    }

    #[must_use]
    pub const fn document_id(&self) -> Option<&DocumentId> {
        match self {
            Self::RevisionCreated { document_id, .. }
            | Self::ProposalOpened { document_id, .. }
            | Self::ProposalAccepted { document_id, .. }
            | Self::ProposalRejected { document_id, .. }
            | Self::ProposalSuperseded { document_id, .. } => Some(document_id),
            Self::Other => None,
        }
    }

    #[must_use]
    pub const fn touches_proposals(&self) -> bool {
        matches!(
            self,
            Self::ProposalOpened { .. }
                | Self::ProposalAccepted { .. }
                | Self::ProposalRejected { .. }
                | Self::ProposalSuperseded { .. }
        )
    }
}
