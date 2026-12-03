//! Each domain failure of the knowledge services as one [`KnowledgeFailure`].
//!
//! Every variant is named, so a new one cannot slip through unmapped. A
//! missing space, document or variant, and a document in the trash, are
//! `NotFound`; a refused access is `Forbidden`; a taken slug or a language
//! the space does not hold is the caller's input; a broken store connection
//! is `Unavailable` and any other store failure `Internal`, both carrying
//! their cause for the log.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_knowledge::KnowledgeError;
use systemprompt_knowledge::answer::service::AnswerError;
use systemprompt_knowledge::assets::limits::AssetRefusal;
use systemprompt_knowledge::assets::service::AssetError;
use systemprompt_knowledge::ingest::store::IndexStoreError;
use systemprompt_knowledge::search::service::SearchError;
use systemprompt_models::knowledge::KnowledgeInputError;

use super::KnowledgeFailure;

impl From<KnowledgeError> for KnowledgeFailure {
    fn from(error: KnowledgeError) -> Self {
        match error {
            KnowledgeError::Database(cause) => database(cause),
            KnowledgeError::Property(cause) => Self::Property(cause),
            KnowledgeError::Input(cause) => Self::Input(cause),
            KnowledgeError::SpaceNotFound(_)
            | KnowledgeError::DocumentNotFound(_)
            | KnowledgeError::Trashed(_) => Self::NotFound,
            KnowledgeError::LanguageNotInSpace { lang, .. } => {
                Self::Input(KnowledgeInputError::InvalidLanguage(lang))
            },
            KnowledgeError::MoveIntoOwnSubtree(_) | KnowledgeError::MoveAcrossSpaces(_) => {
                Self::InvalidMove
            },
            KnowledgeError::SiblingSlugTaken { slug } | KnowledgeError::SpaceSlugTaken { slug } => {
                Self::Input(KnowledgeInputError::InvalidSlug(slug))
            },
            KnowledgeError::Forbidden { .. } => Self::Forbidden,
            corrupt @ (KnowledgeError::Corrupt(_) | KnowledgeError::StoredRagMode(_)) => {
                Self::Internal(Box::new(corrupt))
            },
        }
    }
}

fn database(cause: sqlx::Error) -> KnowledgeFailure {
    match cause {
        sqlx::Error::PoolTimedOut
        | sqlx::Error::PoolClosed
        | sqlx::Error::Io(_)
        | sqlx::Error::Tls(_)
        | sqlx::Error::WorkerCrashed => KnowledgeFailure::Unavailable(Box::new(cause)),
        other => KnowledgeFailure::Internal(Box::new(other)),
    }
}

impl From<IndexStoreError> for KnowledgeFailure {
    fn from(error: IndexStoreError) -> Self {
        Self::Unavailable(Box::new(error))
    }
}

impl From<SearchError> for KnowledgeFailure {
    fn from(error: SearchError) -> Self {
        match error {
            SearchError::EmptyQuery => Self::EmptyQuery,
            SearchError::Store(cause) => Self::SearchUnavailable(Box::new(cause)),
        }
    }
}

impl From<AnswerError> for KnowledgeFailure {
    fn from(error: AnswerError) -> Self {
        match error {
            AnswerError::Search(SearchError::EmptyQuery) => Self::EmptyQuery,
            AnswerError::Search(SearchError::Store(cause)) => {
                Self::AnswerUnavailable(Box::new(cause))
            },
            AnswerError::Model(cause) => Self::AnswerUnavailable(Box::new(cause)),
        }
    }
}

impl From<AssetError> for KnowledgeFailure {
    fn from(error: AssetError) -> Self {
        match error {
            AssetError::NotFound => Self::NotFound,
            AssetError::Forbidden => Self::Forbidden,
            AssetError::Refused(AssetRefusal::TooLarge { limit, .. }) => Self::TooLarge { limit },
            AssetError::Refused(
                refusal @ (AssetRefusal::Empty
                | AssetRefusal::NoName
                | AssetRefusal::NameTooLong
                | AssetRefusal::NameHasPath),
            ) => Self::AssetRefused(Box::new(refusal)),
            AssetError::Store(cause) => Self::Unavailable(Box::new(cause)),
            AssetError::Storage(cause) => Self::Unavailable(Box::new(cause)),
        }
    }
}
