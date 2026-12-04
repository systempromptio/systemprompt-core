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
//! asked for one. The repository's live writers are counted, and the
//! session's mode, sandbox record and writer slot written, in the one store
//! write transaction that creates it, so no started session is ever read
//! without its mode and two starts in two processes over one store cannot
//! both take the checkout; a start that fails afterwards discards the
//! session, or marks it refused when it cannot be discarded.
//!
//! A relaunched confined runtime resumes its session instead
//! ([`resume`]): the session's mode and sandbox record are rewritten from
//! the launcher's statement, so nothing the runtime wrote into its own store
//! survives a relaunch.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod confined;
mod fork;
mod holder;
mod isolate;
pub(crate) mod persist;
mod reconcile;
pub(crate) mod record;
mod slots;

use std::path::PathBuf;
use std::sync::Arc;

use crate::environment::availability::{self, AvailabilityInputs};
use crate::environment::{
    AbsolutePath, ExecutionMode, InstanceSandboxCeiling, NetworkDestination, SandboxPolicy,
    SandboxPreset, sandbox,
};
use crate::store::{SessionId, StoreError};
use crate::workspace::isolation::{Cleanup, WorkspaceIsolation};
use serde::{Deserialize, Serialize};
use systemprompt_models::session::Session;
use systemprompt_models::sessions::SessionIsolation;

pub(crate) use confined::Confined;
pub use confined::{ConfinementRefused, ProcessConfinement};
pub(crate) use fork::fork;
pub(crate) use holder::Holder;
pub(crate) use persist::claim;
pub use record::RecordError;

use crate::run::error::EngineError;
use crate::run::inner::Inner;
use crate::run::session;

/// What the instance sets for a confined session: the preset its policy
/// starts from, the instance's own address the preset always admits, and the
/// most any widening may reach.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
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
    reconcile::once(inner).await;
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
    let (requested, ticket) = slots::placed(
        (mode, start.writes, is_repository),
        &config.worktree.root,
        start.isolation,
    )?;
    let placement = persist::Placement {
        mode,
        requested,
        writes: start.writes,
        is_repository,
        repository: isolate::repository(&config).await,
    };
    let holder = inner.holder_token();
    let starting = inner.starting.lock().await;
    let decide = move |live: &[Session]| {
        let own_copy = placement.own_copy(live)?;
        let started = record::Started {
            mode,
            isolation: if own_copy {
                SessionIsolation::Pending
            } else {
                SessionIsolation::None
            },
            sandbox,
            writes: placement.writes,
            writer: (!own_copy && placement.writes).then_some(placement.repository),
            holder,
        };
        let metadata = started.metadata().map_err(EngineError::from)?;
        Ok((metadata, own_copy))
    };
    let placed = session::create_placed(inner, &start.directory, decide).await;
    drop(starting);
    let (created, own_copy) = match placed {
        Ok(placed) => placed,
        Err(error) => {
            slots::settle(ticket, None);
            return Err(error);
        },
    };
    slots::settle(ticket, (!own_copy).then_some(&created.id));
    if !own_copy {
        tracing::info!(session = %created.id, mode = %mode, "session started");
        return Ok(created);
    }
    let session = own_copy_for(inner, &created, &start.directory, start.base).await?;
    tracing::info!(session = %session.id, mode = %mode, "session started");
    Ok(session)
}

// Why: Makes a placed session's own working copy and records it, or discards
// the session when that fails, so no session is left `Pending`.
async fn own_copy_for(
    inner: &Arc<Inner>,
    created: &Session,
    directory: &std::path::Path,
    base: Option<String>,
) -> Result<Session, EngineError> {
    let placed = isolate::working_copy(inner, &created.id, directory, base).await;
    let recorded = match placed {
        Ok((path, isolation)) => {
            persist::working_copy(&inner.db, &created.id, path, &isolation).await
        },
        Err(error) => Err(error),
    };
    if let Err(error) = &recorded {
        discard(inner, &created.id, error).await;
    }
    recorded
}

// Why: The record a confined start writes: the launcher's statement, which
// must name this session's preset policy with nothing granted yet, checked
// against the kernel again before the session is made.
fn sandbox_record(
    inner: &Inner,
    directory: &std::path::Path,
    settings: &SandboxSettings,
) -> Result<record::SandboxRecord, ConfinementRefused> {
    let (environment, process) = inner.confined.environment()?;
    sandbox::verify(environment.policy()).map_err(ConfinementRefused::Unverified)?;
    let workspace = AbsolutePath::try_new(directory.to_path_buf())
        .map_err(|_relative| ConfinementRefused::OtherPolicy)?;
    let initial = SandboxPolicy::preset(settings.preset, workspace, settings.instance.clone());
    if initial != process.initial || !process.granted.is_empty() {
        return Err(ConfinementRefused::OtherPolicy);
    }
    Ok(record::SandboxRecord::of(&process))
}

async fn discard(inner: &Arc<Inner>, id: &SessionId, cause: &EngineError) {
    slots::release(id);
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
    let mode = record::mode(session)?;
    let unconfined = |reason| EngineError::Unconfined { mode, reason };
    match mode {
        ExecutionMode::Unrestricted => {},
        ExecutionMode::Remote => return Err(unconfined(ConfinementRefused::RemoteRole)),
        ExecutionMode::Sandboxed => {
            inner.confined.environment().map_err(unconfined)?;
        },
    }
    let isolation = record::isolation(session)?;
    if isolation == SessionIsolation::Pending {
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

// Why: The session a relaunched confined runtime continues. Its mode and
// sandbox record are rewritten from the launcher's statement in one store
// update, whatever the runtime wrote there before, and it is then admitted as
// any confined session is.
pub(crate) async fn resume(inner: &Arc<Inner>, id: &SessionId) -> Result<Session, EngineError> {
    reconcile::once(inner).await;
    let mode = ExecutionMode::Sandboxed;
    let (_, process) = inner
        .confined
        .environment()
        .map_err(|reason| EngineError::Unconfined { mode, reason })?;
    let copy =
        serde_json::to_value(record::SandboxRecord::of(&process)).map_err(StoreError::from)?;
    let recorded = serde_json::to_value(mode).map_err(StoreError::from)?;
    let key = id.clone();
    let session = inner
        .db
        .run(move |store| {
            store.update_session(&key, |session| {
                session.metadata.insert(record::MODE.to_owned(), recorded);
                session.metadata.insert(record::SANDBOX.to_owned(), copy);
            })
        })
        .await?;
    admissible(inner, &session)?;
    Ok(session)
}

pub(crate) async fn release_writer(inner: &Inner, id: &SessionId) -> Result<(), EngineError> {
    persist::release_writer(&inner.db, id).await
}
