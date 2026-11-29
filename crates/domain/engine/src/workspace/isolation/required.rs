//! The rule that decides whether a session gets its own working copy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::engine::SessionId;

use super::error::IsolationRefused;

/// Where a session works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceIsolation {
    /// The session works in the directory it was opened on.
    Shared,
    /// The session gets its own linked working copy and branch.
    Worktree,
}

/// The isolation a starting session gets.
///
/// `requested` is what the user chose, `None` for the default; `writes` is
/// whether the session may change files; `writing` are the live sessions
/// already writing in the same repository (or directory). The first session
/// shares the directory by default. A second writing session on a repository
/// with a live writer must have its own copy: asking to share is refused, and
/// outside a repository, where no copy can be made, it is refused outright.
pub fn required_isolation(
    requested: Option<WorkspaceIsolation>,
    writes: bool,
    is_repository: bool,
    writing: &[SessionId],
) -> Result<WorkspaceIsolation, IsolationRefused> {
    if requested == Some(WorkspaceIsolation::Worktree) && !is_repository {
        return Err(IsolationRefused::WorktreeUnavailable);
    }
    let active = writing.first().filter(|_| writes);
    let Some(active) = active else {
        return Ok(requested.unwrap_or(WorkspaceIsolation::Shared));
    };
    if !is_repository {
        return Err(IsolationRefused::SecondWriterOutsideRepository {
            active: active.clone(),
        });
    }
    if requested == Some(WorkspaceIsolation::Shared) {
        return Err(IsolationRefused::SharedWhileWriting {
            active: active.clone(),
        });
    }
    Ok(WorkspaceIsolation::Worktree)
}
