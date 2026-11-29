//! Starting a session in a chosen execution mode.
//!
//! The mode is judged first, for this surface and platform, and an
//! unavailable one refuses the start with its reason; nothing substitutes
//! another mode. `Remote` never starts in a local engine: it runs in the
//! instance's remote role. `Sandboxed` starts only in a process its launcher
//! already confined, with the session's own policy: the engine never builds
//! a sandbox around tools in an unconfined process.
//!
//! The session is then placed: in the directory it was opened on, or in its
//! own working copy when another session already writes there or the caller
//! asked for one. Its mode, sandbox record and writer slot are written in the
//! store operation that creates it, so no started session is ever read
//! without its mode; a start that fails afterwards discards the session, or
//! marks it refused when it cannot be discarded.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod confined;
mod isolate;
pub(crate) mod persist;
pub(crate) mod record;

use std::path::PathBuf;
use std::sync::Arc;

use crate::environment::availability::{self, AvailabilityInputs};
use crate::environment::{
    AbsolutePath, ExecutionMode, InstanceSandboxCeiling, NetworkDestination, SandboxPolicy,
    SandboxPreset,
};
use crate::store::{Session, SessionId};
use crate::workspace::isolation::{Cleanup, WorkspaceIsolation, required_isolation};
use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::SessionIsolation;

pub(crate) use confined::Confined;
pub use confined::{ConfinementRefused, ProcessConfinement};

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
    let unconfined = |reason| EngineError::Unconfined { mode, reason };
    if mode == ExecutionMode::Remote {
        return Err(unconfined(ConfinementRefused::RemoteRole));
    }
    let settings = match (mode, start.sandbox.clone()) {
        (ExecutionMode::Unrestricted, _) => None,
        (_, Some(settings)) => Some(settings),
        (_, None) => return Err(EngineError::NoSandboxSettings { mode }),
    };
    let sandbox = match &settings {
        None => None,
        Some(settings) => {
            Some(sandbox_record(inner, &start.directory, settings).map_err(unconfined)?)
        },
    };
    let config = inner.config(&start.directory).await?;
    let is_repository = config.worktree.git_dir.is_some();
    let repository = isolate::repository(&config).await;
    let starting = inner.starting.lock().await;
    let writing = persist::writers(inner, &repository).await?;
    let isolation = required_isolation(start.isolation, start.writes, is_repository, &writing)?;
    let own_copy = isolation == WorkspaceIsolation::Worktree;
    if own_copy && sandbox.is_some() {
        return Err(unconfined(ConfinementRefused::WorkingCopy));
    }
    let started = record::Started {
        mode,
        isolation: if own_copy {
            SessionIsolation::Pending
        } else {
            SessionIsolation::None
        },
        sandbox,
        writer: (!own_copy && start.writes).then_some(repository),
    };
    let metadata = started.metadata().map_err(EngineError::from)?;
    let created = session::create_with(inner, &start.directory, None, metadata).await?;
    drop(starting);
    if !own_copy {
        tracing::info!(session = %created.id, mode = %mode, "session started");
        return Ok(created);
    }
    let placed = isolate::working_copy(inner, &created.id, &start.directory, start.base).await;
    let recorded = match placed {
        Ok((directory, isolation)) => {
            persist::working_copy(&inner.db, &created.id, directory, &isolation).await
        },
        Err(error) => Err(error),
    };
    match recorded {
        Ok(session) => {
            tracing::info!(session = %session.id, mode = %mode, "session started");
            Ok(session)
        },
        Err(error) => {
            discard(inner, &created.id, &error).await;
            Err(error)
        },
    }
}

fn sandbox_record(
    inner: &Inner,
    directory: &std::path::Path,
    settings: &SandboxSettings,
) -> Result<record::SandboxRecord, ConfinementRefused> {
    let (_, process) = inner.confined.environment()?;
    let workspace = AbsolutePath::try_new(directory.to_path_buf())
        .map_err(|_relative| ConfinementRefused::OtherPolicy)?;
    let initial = SandboxPolicy::preset(settings.preset, workspace, settings.instance.clone());
    if initial != process.policy {
        return Err(ConfinementRefused::OtherPolicy);
    }
    Ok(record::SandboxRecord {
        context_id: ContextId::generate(),
        initial,
        ceiling: settings.ceiling.clone(),
        granted: Vec::new(),
    })
}

async fn discard(inner: &Arc<Inner>, id: &SessionId, cause: &EngineError) {
    let Err(error) = session::delete(inner, id).await else {
        return;
    };
    tracing::warn!(session = %id, error = %error, "a session that failed to start was kept");
    if let Err(error) = persist::refuse(&inner.db, id, &cause.describe()).await {
        tracing::error!(session = %id, error = %error, "a session that failed to start could not be marked refused");
    }
}

// Why: Whether a session may run a turn in this process: never one refused at
// start or whose working copy is still being made, a `Remote` one never,
// and a `Sandboxed` one only in a process confined for it. Checked before
// the turn opens its directory, so a confined session never makes an
// unconfined process start its language or MCP servers.
pub(crate) fn admissible(inner: &Inner, session: &Session) -> Result<(), EngineError> {
    let mode = record::mode(session).map_err(|reason| EngineError::UnreadableRecord { reason })?;
    let unconfined = |reason| EngineError::Unconfined { mode, reason };
    match mode {
        ExecutionMode::Unrestricted => {},
        ExecutionMode::Remote => return Err(unconfined(ConfinementRefused::RemoteRole)),
        ExecutionMode::Sandboxed => {
            inner.confined.environment().map_err(unconfined)?;
        },
    }
    if record::isolation(session).is_ok_and(|isolation| isolation == SessionIsolation::Pending) {
        return Err(EngineError::Busy {
            id: session.id.clone(),
        });
    }
    Ok(())
}

pub(crate) async fn remove_working_copy(
    inner: &Inner,
    id: &SessionId,
    cleanup: Cleanup,
) -> Result<bool, EngineError> {
    let session = inner.session(id).await?;
    isolate::remove(inner, &session, cleanup).await
}

// Why: The policy a launcher relaunches a confined session's runtime with: the
// recorded policy with every grant applied, within the current ceiling.
pub(crate) async fn relaunch_policy(
    inner: &Inner,
    id: &SessionId,
    current: Option<&InstanceSandboxCeiling>,
) -> Result<SandboxPolicy, EngineError> {
    let session = inner.session(id).await?;
    let stored =
        record::sandbox(&session).map_err(|reason| EngineError::UnreadableRecord { reason })?;
    let policy = stored
        .policy(current)
        .map_err(|reason| EngineError::UnreadableRecord { reason })?;
    Ok(policy.current().clone())
}
