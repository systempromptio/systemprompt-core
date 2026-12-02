//! The knowledge store's error.
//!
//! Repository calls propagate with `?`; the HTTP and MCP layers map each
//! variant to their own answer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{KnowledgeDocumentId, KnowledgeSpaceId};
use systemprompt_models::knowledge::{
    KnowledgeInputError, KnowledgeLevel, PropertyError, UnknownRagMode,
};

/// Why a knowledge read or write failed.
#[derive(Debug, thiserror::Error)]
pub enum KnowledgeError {
    #[error("knowledge store failure")]
    Database(#[from] sqlx::Error),
    #[error("invalid properties")]
    Property(#[from] PropertyError),
    #[error("invalid input")]
    Input(#[from] KnowledgeInputError),
    #[error("space {0} not found")]
    SpaceNotFound(KnowledgeSpaceId),
    #[error("document {0} not found")]
    DocumentNotFound(KnowledgeDocumentId),
    #[error("language `{lang}` is not one of the languages of space {space}")]
    LanguageNotInSpace {
        lang: String,
        space: KnowledgeSpaceId,
    },
    #[error("document {0} cannot move below itself")]
    MoveIntoOwnSubtree(KnowledgeDocumentId),
    #[error("document {0} cannot move to another space")]
    MoveAcrossSpaces(KnowledgeDocumentId),
    #[error("document {0} is in the trash")]
    Trashed(KnowledgeDocumentId),
    #[error("a sibling already uses the slug `{slug}`")]
    SiblingSlugTaken { slug: String },
    #[error("a space already uses the slug `{slug}`")]
    SpaceSlugTaken { slug: String },
    #[error("this needs {needed:?} access")]
    Forbidden { needed: KnowledgeLevel },
    #[error("a stored {0} is not one the store knows")]
    Corrupt(&'static str),
    #[error("a stored retrieval mode is not one the store knows")]
    StoredRagMode(#[from] UnknownRagMode),
}
