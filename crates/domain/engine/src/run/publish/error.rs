//! [`PublishError`]: a failure of the local journal.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

/// A failure of the local journal. The instance's answers are not errors
/// of this kind: they are [`super::PublishState`]s.
#[derive(Debug, thiserror::Error)]
pub enum PublishError {
    #[error("the publish journal could not be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("a publish journal entry is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("publish journal {} holds event {found} where {expected} is next", .path.display())]
    OutOfOrder {
        path: PathBuf,
        expected: u64,
        found: u64,
    },
}
