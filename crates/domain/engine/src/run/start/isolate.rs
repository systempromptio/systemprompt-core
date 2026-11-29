//! Placing a starting session: the repository it writes in, the
//! second-writer rule over that repository's live writers, and the working
//! copy a session gets when the rule or the caller asks for one; and
//! removing that copy again.
//!
//! A repository is keyed by its canonical common git directory, so a linked
//! working copy or a symlinked path opens the same repository. Only sessions
//! that share a repository's directory are its writers: a session in its own
//! working copy writes elsewhere. The writers are read from the store, so
//! they survive a restart, and a session stops being one when it is deleted,
//! archived, refused, or its working copy is removed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use crate::config::Loaded;
use crate::environment::HostEnvironment;
use crate::store::{Session, SessionId};
use crate::workspace::isolation::{
    BaseRef, BranchName, Cleanup, IsolatedCopy, WorktreeRequest, common_dir,
};
use systemprompt_models::sessions::SessionIsolation;

use super::{persist, record};
use crate::run::error::EngineError;
use crate::run::inner::Inner;

const WORKTREES: &str = "worktrees";

pub(super) async fn repository(config: &Loaded) -> PathBuf {
    let root = config.worktree.root.clone();
    let key = if config.worktree.git_dir.is_some() {
        match common_dir(&HostEnvironment::new(), &root).await {
            Ok(common) => common,
            Err(error) => {
                tracing::debug!(error = %error, "the repository's git directory was not found");
                root
            },
        }
    } else {
        root
    };
    std::fs::canonicalize(&key).unwrap_or(key)
}

pub(super) async fn working_copy(
    inner: &Inner,
    session: &SessionId,
    directory: &Path,
    base: Option<String>,
) -> Result<(PathBuf, SessionIsolation), EngineError> {
    let request = WorktreeRequest {
        session: session.clone(),
        repository: directory.to_path_buf(),
        root: inner.paths.data.join(WORKTREES),
        base,
        branch: None,
    };
    let copy = IsolatedCopy::create(&HostEnvironment::new(), request).await?;
    let placed = directory
        .strip_prefix(&copy.repository)
        .map_or_else(|_| copy.path.clone(), |inside| copy.path.join(inside));
    tracing::info!(
        session = %session,
        path = %copy.path.display(),
        branch = %copy.branch,
        "session works in its own working copy"
    );
    Ok((
        placed,
        SessionIsolation::WorkingCopy {
            path: copy.path,
            branch: copy.branch.as_str().to_owned(),
            repository: copy.repository,
            base: copy.base.name,
            base_commit: copy.base.commit,
        },
    ))
}

// Why: Removes a session's working copy. Refused while the session runs, and
// unless the recorded path is this engine's copy for this session and the
// branch is the session's own, so an edited record cannot choose what is
// force-removed or which branch is deleted. The session's writer slot is
// released either way the copy goes.
pub(super) async fn remove(
    inner: &Inner,
    session: &Session,
    cleanup: Cleanup,
) -> Result<bool, EngineError> {
    if inner.runs.is_running(&session.id) {
        return Err(EngineError::Busy {
            id: session.id.clone(),
        });
    }
    let isolation =
        record::isolation(session).map_err(|reason| EngineError::UnreadableRecord { reason })?;
    let SessionIsolation::WorkingCopy {
        path,
        branch,
        repository,
        base,
        base_commit,
    } = isolation
    else {
        persist::release_writer(&inner.db, &session.id).await?;
        return Ok(false);
    };
    let expected = inner.paths.data.join(WORKTREES).join(session.id.as_str());
    let own = BranchName::for_session(&session.id)?;
    if path != expected || branch != own.as_str() {
        return Err(EngineError::UnexpectedWorkingCopy { path });
    }
    let copy = IsolatedCopy {
        session: session.id.clone(),
        repository,
        path,
        branch: own,
        base: BaseRef {
            name: base,
            commit: base_commit,
        },
    };
    copy.remove(&HostEnvironment::new(), cleanup).await?;
    persist::release_writer(&inner.db, &session.id).await?;
    Ok(true)
}
