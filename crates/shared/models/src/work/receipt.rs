//! [`DocumentEditReceipt`]: the typed metadata of a document edit's tool
//! result.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use systemprompt_identifiers::{DocumentId, DocumentProposalId, DocumentRevisionId};

/// What a document edit left behind: a proposal waiting for the person, or a
/// revision that landed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum DocumentEditReceipt {
    Proposed {
        document_id: DocumentId,
        proposal_id: DocumentProposalId,
        revision_id: DocumentRevisionId,
    },
    Landed {
        document_id: DocumentId,
        revision_id: DocumentRevisionId,
    },
}

impl DocumentEditReceipt {
    #[must_use]
    pub const fn document_id(&self) -> &DocumentId {
        match self {
            Self::Proposed { document_id, .. } | Self::Landed { document_id, .. } => document_id,
        }
    }

    #[must_use]
    pub const fn proposal_id(&self) -> Option<&DocumentProposalId> {
        match self {
            Self::Proposed { proposal_id, .. } => Some(proposal_id),
            Self::Landed { .. } => None,
        }
    }
}
