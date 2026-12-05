//! Why one grant of `admin documents grant` failed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_files::documents::DocumentsError;
use systemprompt_identifiers::UserId;
use systemprompt_identifiers::error::IdValidationError;
use systemprompt_traits::RepositoryError;
use systemprompt_users::UserError;

#[derive(Debug, thiserror::Error)]
pub enum GrantFailure {
    #[error("expected 4 tab-separated fields, found {found}")]
    Fields { found: usize },

    #[error("the line is longer than {max} bytes")]
    LineTooLong { max: usize },

    #[error("target kind must be document or folder")]
    Kind,

    #[error("level must be view, comment or edit")]
    Level,

    #[error("invalid {field}")]
    Id {
        field: &'static str,
        #[source]
        source: IdValidationError,
    },

    #[error("{kind} {id} not found or in the trash")]
    TargetNotFound { kind: &'static str, id: String },

    #[error("the owner {owner} is not an active user, so nobody can share on their behalf")]
    OwnerInactive { owner: UserId },

    #[error("no active user {grantee}")]
    NoUserId { grantee: UserId },

    #[error("no active user has the verified email {grantee}")]
    NoVerifiedEmail { grantee: String },

    #[error("{grantee} owns the target; the owner is never granted a level")]
    GranteeIsOwner { grantee: UserId },

    #[error("the document store is disabled on this installation (files.documents.enabled)")]
    StoreDisabled,

    #[error(transparent)]
    Documents(Box<DocumentsError>),

    #[error(transparent)]
    Users(Box<UserError>),

    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<UserError> for GrantFailure {
    fn from(error: UserError) -> Self {
        Self::Users(Box::new(error))
    }
}

impl From<DocumentsError> for GrantFailure {
    fn from(error: DocumentsError) -> Self {
        Self::Documents(Box::new(error))
    }
}
