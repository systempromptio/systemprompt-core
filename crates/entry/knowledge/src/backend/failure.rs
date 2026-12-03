//! How a knowledge operation is refused or fails.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_models::knowledge::exchange::KnowledgeRevisionConflict;
use systemprompt_models::knowledge::{KnowledgeInputError, PropertyError};

pub type BoxedCause = Box<dyn std::error::Error + Send + Sync>;

/// A refused or failed knowledge operation.
///
/// The refusals carry what the caller can act on; `Unavailable`,
/// `AnswerUnavailable` and `Internal` carry their cause for the log only.
#[derive(Debug, thiserror::Error)]
pub enum KnowledgeFailure {
    #[error("no such space, document, variant or file")]
    NotFound,
    #[error("you may not do this here")]
    Forbidden,
    #[error(transparent)]
    Input(#[from] KnowledgeInputError),
    #[error(transparent)]
    Property(#[from] PropertyError),
    #[error("the query is empty")]
    EmptyQuery,
    #[error("the variant is at revision {}, not {}", .0.current, .0.expected)]
    RevisionConflict(KnowledgeRevisionConflict),
    #[error("the slug `{slug}` is already taken here")]
    SlugTaken { slug: String },
    #[error("a move may not put a document under itself or into another space")]
    InvalidMove,
    #[error("the file was refused: {0}")]
    AssetRefused(#[source] BoxedCause),
    #[error("the file is larger than {limit} bytes")]
    TooLarge { limit: u64 },
    #[error("search is unavailable")]
    SearchUnavailable(#[source] BoxedCause),
    #[error("answers are unavailable")]
    AnswerUnavailable(#[source] BoxedCause),
    #[error("the knowledge store is unavailable")]
    Unavailable(#[source] BoxedCause),
    #[error("the knowledge operation failed")]
    Internal(#[source] BoxedCause),
}

impl KnowledgeFailure {
    #[must_use]
    pub const fn key(&self) -> &'static str {
        match self {
            Self::NotFound => "knowledge_not_found",
            Self::Forbidden => "knowledge_forbidden",
            Self::Input(_) => "invalid_input",
            Self::Property(_) => "invalid_property",
            Self::EmptyQuery => "empty_query",
            Self::RevisionConflict(_) => "revision_conflict",
            Self::SlugTaken { .. } => "slug_taken",
            Self::InvalidMove => "invalid_move",
            Self::AssetRefused(_) => "asset_refused",
            Self::TooLarge { .. } => "too_large",
            Self::SearchUnavailable(_) => "search_unavailable",
            Self::AnswerUnavailable(_) => "answer_unavailable",
            Self::Unavailable(_) => "knowledge_unavailable",
            Self::Internal(_) => "internal",
        }
    }
}
