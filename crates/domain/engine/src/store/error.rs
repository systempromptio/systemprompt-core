//! The store's error type.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::store::id::IdError;

/// Every way a store operation can fail.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("JSON could not be encoded or decoded")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Id(#[from] IdError),
    #[error("{kind} {id} not found")]
    NotFound { kind: &'static str, id: String },
    #[error("the {kind} {id} a row refers to does not exist")]
    Dangling { kind: &'static str, id: String },
    #[error("part {id} does not hold text")]
    NotText { id: String },
    #[error("artifact {id} is at version {current_version}, not {base_version}")]
    StaleArtifact {
        id: String,
        base_version: u32,
        current_version: u32,
    },
}

pub type Result<T, E = StoreError> = std::result::Result<T, E>;

pub(crate) fn not_found(kind: &'static str, id: impl std::fmt::Display) -> StoreError {
    StoreError::NotFound {
        kind,
        id: id.to_string(),
    }
}

pub(crate) fn dangling(kind: &'static str, id: impl std::fmt::Display) -> StoreError {
    StoreError::Dangling {
        kind,
        id: id.to_string(),
    }
}
