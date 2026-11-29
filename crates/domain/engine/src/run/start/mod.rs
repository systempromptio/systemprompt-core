//! Starting a session in a chosen execution mode.
//!
//! The mode is judged first, for this surface and platform, and an
//! unavailable one refuses the start with its reason; nothing substitutes
//! another mode. The session is then placed: in the directory it was opened
//! on, or in its own working copy when another session already writes there
//! or the caller asked for one. A confined mode builds its sandbox policy
//! from the instance's preset over the directory the session works in, with
//! the instance's ceiling kept beside it for every later widening. All of it
//! is recorded on the session, so a restart reads the same mode, policy and
//! placement back.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod isolate;
pub(crate) mod record;

use std::path::PathBuf;
use std::sync::Arc;

use crate::environment::availability::{self, AvailabilityInputs};
use crate::environment::{
    AbsolutePath, ExecutionMode, InstanceSandboxCeiling, NetworkDestination, SandboxPolicy,
    SandboxPreset,
};
use crate::store::{Session, SessionId};
use crate::workspace::isolation::{Cleanup, WorkspaceIsolation};
use systemprompt_identifiers::ContextId;

pub(crate) use isolate::Writers;

use crate::run::error::EngineError;
use crate::run::inner::Inner;
use crate::run::session;

/// What the instance sets for a confined session: the preset its policy
/// starts from, the instance's own address the preset always admits, and the
/// most any widening may reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxSettings {
    pub preset: SandboxPreset,
    pub instance: NetworkDestination,
    pub ceiling: InstanceSandboxCeiling,
}

/// A request to start a session.
///
/// `availability` describes this surface, platform and the policies over
/// them; `sandbox` is required by every mode but `Unrestricted`. `writes`
/// says the session will change files, which is what the second-writer rule
/// counts; `isolation` is the placement asked for, if any, and `base` the
/// ref a working copy branches from (the repository's current branch when
/// absent).
#[derive(Debug, Clone)]
pub struct SessionStart<'a> {
    pub directory: PathBuf,
    pub mode: ExecutionMode,
    pub availability: AvailabilityInputs<'a>,
    pub sandbox: Option<SandboxSettings>,
    pub writes: bool,
    pub isolation: Option<WorkspaceIsolation>,
    pub base: Option<String>,
}

pub(crate) async fn start(
    inner: &Arc<Inner>,
    start: SessionStart<'_>,
) -> Result<Session, EngineError> {
    let mode = availability::require(&start.availability, start.mode).map_err(|reason| {
        EngineError::ModeUnavailable {
            mode: start.mode,
            reason,
        }
    })?;
    let settings = match (mode, start.sandbox.clone()) {
        (ExecutionMode::Unrestricted, _) => None,
        (_, Some(settings)) => Some(settings),
        (_, None) => return Err(EngineError::NoSandboxSettings { mode }),
    };
    let config = inner.config(&start.directory).await?;
    let repository = config.worktree.root.clone();
    let is_repository = config.worktree.git_dir.is_some();
    let created = session::create(inner, &start.directory, None, None, None).await?;
    let placed = isolate::place(inner, &created.id, &repository, is_repository, &start).await;
    let placement = match placed {
        Ok(placement) => placement,
        Err(error) => {
            discard(inner, &created.id).await;
            return Err(error);
        },
    };
    let sandbox = if let Some(settings) = settings {
        let Ok(workspace) = AbsolutePath::try_new(placement.directory.clone()) else {
            discard(inner, &created.id).await;
            return Err(EngineError::RelativeDirectory {
                path: placement.directory,
            });
        };
        Some(record::SandboxRecord {
            context_id: ContextId::generate(),
            initial: SandboxPolicy::preset(settings.preset, workspace, settings.instance),
            ceiling: settings.ceiling,
            granted: Vec::new(),
        })
    } else {
        None
    };
    let started = record::Started {
        mode,
        directory: placement.directory,
        isolation: placement.isolation,
        sandbox,
    };
    match record::write_started(&inner.db, &created.id, &started).await {
        Ok(session) => {
            tracing::info!(session = %session.id, mode = %mode, "session started");
            Ok(session)
        },
        Err(error) => {
            discard(inner, &created.id).await;
            Err(error)
        },
    }
}

async fn discard(inner: &Arc<Inner>, id: &SessionId) {
    if let Err(error) = session::delete(inner, id).await {
        tracing::warn!(session = %id, error = %error, "a session that failed to start was kept");
    }
}

pub(crate) async fn remove_working_copy(
    inner: &Inner,
    id: &SessionId,
    cleanup: Cleanup,
) -> Result<bool, EngineError> {
    let session = inner.session(id).await?;
    isolate::remove(&session, cleanup).await
}
