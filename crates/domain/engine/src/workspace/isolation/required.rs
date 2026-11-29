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
    Shared,
    Worktree,
}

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
