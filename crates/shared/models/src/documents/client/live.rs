//! [`DocumentLiveEvent`]: what a working pane needs from a document's live
//! channel (`GET /api/v1/documents/{id}/live`).
//!
//! The channel is server-sent events named by [`DocumentEventName`]; each
//! frame's data is the event's JSON payload. Revisions, the proposal
//! transitions, comments created and resolved, shares and access requests
//! decode into their own variant, each naming the user who acted (and, for
//! the opened proposal, the created comment, the share and the access
//! request, the agent they acted through, when one did); every
//! other event, and a known one whose payload does not decode, is `Other`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{
    AgentName, DocumentAccessRequestId, DocumentCommentId, DocumentId, DocumentProposalId,
    DocumentRevisionId, UserId,
};

use crate::documents::access::AccessLevel;
use crate::documents::events::{
    DocumentAccessRequestedEvent, DocumentCommentCreatedEvent, DocumentCommentResolvedEvent,
    DocumentEventName, DocumentProposalEvent, DocumentRevisionCreatedEvent, DocumentSharedEvent,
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
        actor: UserId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via_agent: Option<AgentName>,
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
    CommentCreated {
        document_id: DocumentId,
        comment_id: DocumentCommentId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent_id: Option<DocumentCommentId>,
        actor: UserId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via_agent: Option<AgentName>,
    },
    CommentResolved {
        document_id: DocumentId,
        comment_id: DocumentCommentId,
        actor: UserId,
    },
    Shared {
        document_id: DocumentId,
        grantee: UserId,
        level: AccessLevel,
        actor: UserId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment_id: Option<DocumentCommentId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via_agent: Option<AgentName>,
    },
    AccessRequested {
        document_id: DocumentId,
        request_id: DocumentAccessRequestId,
        level: AccessLevel,
        actor: UserId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        via_agent: Option<AgentName>,
    },
    Other,
}

impl DocumentLiveEvent {
    #[must_use]
    pub fn decode(event: &str, data: &str) -> Self {
        match DocumentEventName::from_name(event) {
            Some(DocumentEventName::RevisionCreated) => serde_json::from_str::<
                DocumentRevisionCreatedEvent,
            >(data)
            .map_or(Self::Other, |created| Self::RevisionCreated {
                document_id: created.document_id,
                revision_id: created.revision_id,
            }),
            Some(
                name @ (DocumentEventName::ProposalOpened
                | DocumentEventName::ProposalAccepted
                | DocumentEventName::ProposalRejected
                | DocumentEventName::ProposalSuperseded),
            ) => serde_json::from_str::<DocumentProposalEvent>(data)
                .map_or(Self::Other, |proposal| Self::proposal(name, proposal)),
            Some(DocumentEventName::CommentCreated) => {
                Self::parsed(data, |created: DocumentCommentCreatedEvent| {
                    Self::CommentCreated {
                        document_id: created.document_id,
                        comment_id: created.comment_id,
                        parent_id: created.parent_id,
                        actor: created.author_id,
                        via_agent: created.via_agent,
                    }
                })
            },
            Some(DocumentEventName::CommentResolved) => {
                Self::parsed(data, |resolved: DocumentCommentResolvedEvent| {
                    Self::CommentResolved {
                        document_id: resolved.document_id,
                        comment_id: resolved.comment_id,
                        actor: resolved.resolved_by,
                    }
                })
            },
            Some(DocumentEventName::Shared) => {
                Self::parsed(data, |shared: DocumentSharedEvent| Self::Shared {
                    document_id: shared.document_id,
                    grantee: shared.recipient_user_id,
                    level: shared.level,
                    actor: shared.by,
                    comment_id: shared.comment_id,
                    via_agent: shared.via_agent,
                })
            },
            Some(DocumentEventName::AccessRequested) => {
                Self::parsed(data, |requested: DocumentAccessRequestedEvent| {
                    Self::AccessRequested {
                        document_id: requested.document_id,
                        request_id: requested.request_id,
                        level: requested.level,
                        actor: requested.requester_user_id,
                        via_agent: requested.via_agent,
                    }
                })
            },
            _ => Self::Other,
        }
    }

    fn parsed<T: DeserializeOwned>(data: &str, into: impl FnOnce(T) -> Self) -> Self {
        serde_json::from_str::<T>(data).map_or(Self::Other, into)
    }

    fn proposal(name: DocumentEventName, event: DocumentProposalEvent) -> Self {
        let DocumentProposalEvent {
            document_id,
            proposal_id,
            landed_revision_id,
            proposer_id,
            via_agent,
            ..
        } = event;
        match name {
            DocumentEventName::ProposalOpened => Self::ProposalOpened {
                document_id,
                proposal_id,
                actor: proposer_id,
                via_agent,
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
            | Self::ProposalSuperseded { document_id, .. }
            | Self::CommentCreated { document_id, .. }
            | Self::CommentResolved { document_id, .. }
            | Self::Shared { document_id, .. }
            | Self::AccessRequested { document_id, .. } => Some(document_id),
            Self::Other => None,
        }
    }

    #[must_use]
    pub const fn actor(&self) -> Option<&UserId> {
        match self {
            Self::ProposalOpened { actor, .. }
            | Self::CommentCreated { actor, .. }
            | Self::CommentResolved { actor, .. }
            | Self::Shared { actor, .. }
            | Self::AccessRequested { actor, .. } => Some(actor),
            Self::RevisionCreated { .. }
            | Self::ProposalAccepted { .. }
            | Self::ProposalRejected { .. }
            | Self::ProposalSuperseded { .. }
            | Self::Other => None,
        }
    }

    #[must_use]
    pub const fn via_agent(&self) -> Option<&AgentName> {
        match self {
            Self::ProposalOpened { via_agent, .. }
            | Self::CommentCreated { via_agent, .. }
            | Self::Shared { via_agent, .. }
            | Self::AccessRequested { via_agent, .. } => via_agent.as_ref(),
            Self::RevisionCreated { .. }
            | Self::ProposalAccepted { .. }
            | Self::ProposalRejected { .. }
            | Self::ProposalSuperseded { .. }
            | Self::CommentResolved { .. }
            | Self::Other => None,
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
