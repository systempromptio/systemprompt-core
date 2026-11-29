//! Placing a starting session: the live writing sessions of each
//! repository, the second-writer rule over them, and the working copy a
//! session gets when the rule or the caller asks for one.
//!
//! Only sessions that share a repository's directory are its writers: a
//! session in its own working copy writes elsewhere. The writers are the
//! live sessions of this engine, released when a session is deleted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::environment::HostEnvironment;
use crate::store::{Session, SessionId};
use crate::workspace::isolation::{
    BaseRef, BranchName, Cleanup, IsolatedCopy, IsolationRefused, WorkspaceIsolation,
    WorktreeRequest, required_isolation,
};
use parking_lot::Mutex;
use systemprompt_models::sessions::SessionIsolation;

use super::{SessionStart, record};
use crate::run::error::EngineError;
use crate::run::inner::Inner;

const WORKTREES: &str = "worktrees";

#[derive(Debug, Default)]
pub(crate) struct Writers(Mutex<HashMap<PathBuf, Vec<SessionId>>>);

impl Writers {
    fn claim(
        &self,
        repository: &Path,
        session: &SessionId,
        start: &SessionStart<'_>,
        is_repository: bool,
    ) -> Result<WorkspaceIsolation, IsolationRefused> {
        let mut writers = self.0.lock();
        let writing = writers.get(repository).map_or(&[][..], Vec::as_slice);
        let isolation = required_isolation(start.isolation, start.writes, is_repository, writing)?;
        if isolation == WorkspaceIsolation::Shared && start.writes {
            writers
                .entry(repository.to_path_buf())
                .or_default()
                .push(session.clone());
        }
        drop(writers);
        Ok(isolation)
    }

    pub(crate) fn release(&self, session: &SessionId) {
        let mut writers = self.0.lock();
        for list in writers.values_mut() {
            list.retain(|writer| writer != session);
        }
        writers.retain(|_, list| !list.is_empty());
    }
}

pub(super) struct Placement {
    pub(super) directory: PathBuf,
    pub(super) isolation: SessionIsolation,
}

pub(super) async fn place(
    inner: &Inner,
    session: &SessionId,
    repository: &Path,
    is_repository: bool,
    start: &SessionStart<'_>,
) -> Result<Placement, EngineError> {
    let isolation = inner
        .writers
        .claim(repository, session, start, is_repository)?;
    if isolation == WorkspaceIsolation::Shared {
        return Ok(Placement {
            directory: start.directory.clone(),
            isolation: SessionIsolation::None,
        });
    }
    let request = WorktreeRequest {
        session: session.clone(),
        repository: start.directory.clone(),
        root: inner.paths.data.join(WORKTREES),
        base: start.base.clone(),
        branch: None,
    };
    let copy = IsolatedCopy::create(&HostEnvironment::new(), request).await?;
    let directory = start
        .directory
        .strip_prefix(&copy.repository)
        .map_or_else(|_| copy.path.clone(), |inside| copy.path.join(inside));
    tracing::info!(
        session = %session,
        path = %copy.path.display(),
        branch = %copy.branch,
        "session works in its own working copy"
    );
    Ok(Placement {
        directory,
        isolation: SessionIsolation::WorkingCopy {
            path: copy.path,
            branch: copy.branch.as_str().to_owned(),
            repository: copy.repository,
            base: copy.base.name,
            base_commit: copy.base.commit,
        },
    })
}

pub(super) async fn remove(session: &Session, cleanup: Cleanup) -> Result<bool, EngineError> {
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
        return Ok(false);
    };
    let copy = IsolatedCopy {
        session: session.id.clone(),
        repository,
        path,
        branch: BranchName::parse(&branch)?,
        base: BaseRef {
            name: base,
            commit: base_commit,
        },
    };
    copy.remove(&HostEnvironment::new(), cleanup).await?;
    Ok(true)
}
