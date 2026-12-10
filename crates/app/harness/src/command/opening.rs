//! How a run opens its session: a new unconfined one, a new one holding
//! session rules from its start (the remote role's first launch), the remote
//! role's own session re-opened on a relaunch with the rules it holds, or, in
//! a confined runtime, the session its launcher started it for.
//!
//! A confined runtime states its launcher's confinement to the engine first,
//! which the kernel must confirm, then starts its `Sandboxed` session on the
//! first launch or resumes it on a relaunch: its store starts empty, so it
//! restores the changes its launcher handed it, and the resume then rewrites
//! the session's mode and sandbox record from the launcher's statement, so
//! what the runtime reported earlier decides nothing. Its writer slot is given
//! up when the run ends. Inside the sandbox the backend cannot launch another
//! one, so a process the kernel confirms confined counts the backend as there:
//! its launcher judged the mode before it launched. A remote role is confined
//! by its launcher's policy rather than the engine's. Its store starts empty,
//! so it first rebuilds the session from the changes its launcher handed it
//! (`Store::restore_recorded`), then re-opens it; a session the rebuilt
//! store does not hold ends the run as an internal failure, which the role
//! reports as `Failed`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_engine::config::Ruleset;
use systemprompt_engine::environment::availability::{
    AdministratorModePolicy, AvailabilityInputs, RuntimeSurface,
};
use systemprompt_engine::environment::{ExecutionMode, ModeAvailability, sandbox};
use systemprompt_engine::run::{
    Engine, EngineError, ProcessConfinement, SandboxSettings, SessionStart,
};
use systemprompt_engine::store::{Recorded, SessionId};
use systemprompt_models::session::Session;
use systemprompt_models::sessions::InstanceModePolicy;

use crate::command::exit::ExitStatus;
use crate::command::stop::Stop;

pub(crate) enum Opening {
    Create,
    CreateRuled(Ruleset),
    Reopen(Box<Reopening>),
    Confined(Box<ConfinedLaunch>),
}

pub(crate) struct Reopening {
    pub(crate) session: SessionId,
    pub(crate) recorded: Vec<Recorded>,
    pub(crate) restates: bool,
}

pub(crate) struct ConfinedLaunch {
    pub(crate) confinement: ProcessConfinement,
    pub(crate) settings: SandboxSettings,
    pub(crate) session: Option<SessionId>,
    pub(crate) recorded: Vec<Recorded>,
}

impl Opening {
    pub(crate) async fn open(&self, engine: &Engine, workspace: &Path) -> Result<Session, Stop> {
        match self {
            Self::Create => engine
                .create(workspace)
                .await
                .map_err(|error| Stop::of_engine(&error)),
            Self::CreateRuled(rules) => engine
                .create_ruled(workspace, rules)
                .await
                .map_err(|error| Stop::of_engine(&error)),
            Self::Reopen(reopening) => reopen(engine, reopening).await,
            Self::Confined(confined) => start_confined(engine, workspace, confined)
                .await
                .map_err(|error| Stop::of_engine(&error)),
        }
    }

    pub(crate) fn restates(&self) -> bool {
        matches!(self, Self::Reopen(reopening) if reopening.restates)
    }

    pub(crate) async fn close(&self, engine: &Engine, session: &SessionId) {
        if !matches!(self, Self::Confined(_)) {
            return;
        }
        if let Err(error) = engine.release_writer(session).await {
            tracing::warn!(session = %session, error = %error, "the confined session's writer slot was kept");
        }
    }
}

async fn reopen(engine: &Engine, reopening: &Reopening) -> Result<Session, Stop> {
    let id = &reopening.session;
    engine
        .store()
        .restore_recorded(reopening.recorded.iter().cloned());
    match engine.get(id).await {
        Ok(Some(session)) => Ok(session),
        Ok(None) => Err(Stop::new(
            ExitStatus::Internal,
            format!(
                "the state of the session {id} could not be rebuilt: its changes do not hold it"
            ),
        )),
        Err(error) => Err(Stop::of_engine(&error)),
    }
}

async fn start_confined(
    engine: &Engine,
    workspace: &Path,
    confined: &ConfinedLaunch,
) -> Result<Session, EngineError> {
    let ConfinedLaunch {
        confinement,
        settings,
        session,
        recorded,
    } = confined;
    engine.confine(confinement.clone())?;
    if let Some(id) = session {
        engine.store().restore_recorded(recorded.iter().cloned());
        return engine.resume(id).await;
    }
    let instance = InstanceModePolicy::every_mode();
    let administrator = AdministratorModePolicy::default();
    let mut availability = AvailabilityInputs::this_machine(
        RuntimeSurface::Headless,
        false,
        &instance,
        &administrator,
    );
    if sandbox::is_confined() {
        availability.backend = ModeAvailability::Available;
    }
    engine
        .start(SessionStart {
            directory: workspace.to_path_buf(),
            mode: ExecutionMode::Sandboxed,
            availability,
            sandbox: Some(settings.clone()),
            writes: true,
            isolation: None,
            base: None,
        })
        .await
}
