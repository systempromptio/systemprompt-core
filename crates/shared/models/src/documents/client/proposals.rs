//! Reviewing a proposal: one proposal with the blocks it changes, the note a
//! review may carry, and the answer to accepting or rejecting it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};
use systemprompt_identifiers::DocumentNodeId;

use super::documents::DriveRevision;
use super::edits::DriveProposal;

/// How a proposal changes one block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalChangeKind {
    Added,
    Changed,
    Removed,
}

/// One block a proposal touches: its text before and after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveProposalChange {
    pub node: DocumentNodeId,
    pub kind: ProposalChangeKind,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
}

/// `GET /{id}/proposals/{pid}`: the proposal, the outline lines it changes
/// and the blocks it touches against its base.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveProposalDetail {
    pub proposal: DriveProposal,
    #[serde(default)]
    pub lines: Vec<String>,
    #[serde(default)]
    pub changes: Vec<DriveProposalChange>,
}

/// Body of `POST /{id}/proposals/{pid}/accept` and `.../reject`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewNote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `200` of an accept or a reject: the proposal as recorded, the revision an
/// accept landed, and whether it was rebased onto a newer head.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveReviewed {
    pub proposal: DriveProposal,
    #[serde(default)]
    pub revision: Option<DriveRevision>,
    #[serde(default)]
    pub rebased: bool,
}
