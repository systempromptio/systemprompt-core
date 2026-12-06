//! Conversions from codec, targeting and authorization errors into
//! [`DocumentsError`].
//!
//! The conversions lift the variants callers act on to the top level, and
//! read a search's failure: a statement cancelled by the search's statement
//! timeout (SQLSTATE 57014) is a search too broad to run, refused as invalid
//! parameters, never a server failure.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_governance::authz::AuthzError;
use systemprompt_models::authz::SubjectSourceError;
use systemprompt_provider_contracts::documents::{CodecError, TargetError};
use systemprompt_traits::RepositoryError;

use super::{AuthzFailure, DocumentsError};

impl From<CodecError> for DocumentsError {
    fn from(error: CodecError) -> Self {
        match error {
            CodecError::StaleAnchor {
                node,
                expected,
                actual,
                current_text,
            } => Self::StaleAnchor {
                node,
                expected,
                actual,
                current_text,
            },
            CodecError::UnknownNode { node } => Self::UnknownNode { node },
            CodecError::TooLarge { what, size, limit } => Self::TooLarge { what, size, limit },
            other => Self::Codec(other),
        }
    }
}

impl From<TargetError> for DocumentsError {
    fn from(error: TargetError) -> Self {
        match error {
            TargetError::FindNone { find, closest } => Self::FindNone { find, closest },
            TargetError::UnknownNode { node } => Self::UnknownNode { node },
            TargetError::MissingHash { .. } => Self::Codec(CodecError::Malformed {
                detail: "expected_hash is required when node names a node id",
            }),
        }
    }
}

impl From<SubjectSourceError> for DocumentsError {
    fn from(error: SubjectSourceError) -> Self {
        Self::Authz(AuthzFailure::Subjects(error))
    }
}

impl From<AuthzError> for DocumentsError {
    fn from(error: AuthzError) -> Self {
        Self::Authz(AuthzFailure::Catalog(error))
    }
}

const QUERY_CANCELED: &str = "57014";

pub const SEARCH_TOO_BROAD: &str = "the search matches too many documents to answer in time; add \
                                    words or a quoted phrase to narrow it";

impl DocumentsError {
    #[must_use]
    pub fn from_search(error: RepositoryError) -> Self {
        match &error {
            RepositoryError::Database {
                sqlstate: Some(code),
                ..
            } if code == QUERY_CANCELED => Self::InvalidParams {
                detail: SEARCH_TOO_BROAD,
            },
            _ => Self::Repository(error),
        }
    }
}
