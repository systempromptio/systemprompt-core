//! [`LiveModelError`]: every way reading or writing a live replica fails.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::DocumentNodeId;

/// A live replica refused a read or a write.
#[derive(Debug, thiserror::Error)]
pub enum LiveModelError {
    #[error("the replica refused the operation")]
    Engine(#[from] loro::LoroError),
    #[error("the replica could not be encoded")]
    Encode(#[from] loro::LoroEncodeError),
    #[error("the update depends on operations this replica does not hold; join again")]
    DependenciesMissing,
    #[error("no block, row, cell, slide or shape {id} is in the document")]
    Unknown { id: DocumentNodeId },
    #[error("no entry {index} is in the list")]
    NoIndex { index: usize },
    #[error("{id} holds no editable text")]
    NotText { id: DocumentNodeId },
    #[error("{id} belongs to the server and is never removed here")]
    Opaque { id: DocumentNodeId },
    #[error("{id} has no text block before it to join")]
    NoPrevious { id: DocumentNodeId },
    #[error("{id} is not a list item")]
    NotList { id: DocumentNodeId },
    #[error("{id} is not a table")]
    NotTable { id: DocumentNodeId },
    #[error("position {at} is past the end ({len}) of {id}")]
    Range {
        id: DocumentNodeId,
        at: usize,
        len: usize,
    },
    #[error("that kind is not written by this operation")]
    WrongKind,
    #[error("the block kind could not be written")]
    Kind(#[from] serde_json::Error),
}
