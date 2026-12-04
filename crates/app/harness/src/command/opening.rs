//! How a run opens its session: a new unconfined one, or, in a confined
//! runtime, the session its launcher started it for.
//!
//! A confined runtime states its launcher's confinement to the engine first,
//! which the kernel must confirm, then starts its `Sandboxed` session on the
//! first launch or resumes it on a relaunch. Its writer slot is given up when
//! the run ends. Inside the sandbox the backend cannot launch another one,
//! so a process the kernel confirms confined counts the backend as there:
//! its launcher judged the mode before it launched.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;

use systemprompt_engine::environment::availability::{
    AdministratorModePolicy, AvailabilityInputs, RuntimeSurface,
};
use systemprompt_engine::environment::{ExecutionMode, ModeAvailability, sandbox};
use systemprompt_engine::run::{
    Engine, EngineError, ProcessConfinement, SandboxSettings, SessionStart,
};
use systemprompt_engine::store::SessionId;
use systemprompt_models::session::Session;
use systemprompt_models::sessions::InstanceModePolicy;

pub(crate) enum Opening {
    Create,
    Confined(Box<ConfinedLaunch>),
}

pub(crate) struct ConfinedLaunch {
    pub(crate) confinement: ProcessConfinement,
    pub(crate) settings: SandboxSettings,
    pub(crate) session: Option<SessionId>,
}

impl Opening {
    pub(crate) async fn open(
        &self,
        engine: &Engine,
        workspace: &Path,
    ) -> Result<Session, EngineError> {
        let Self::Confined(confined) = self else {
            return engine.create(workspace).await;
        };
        let ConfinedLaunch {
            confinement,
            settings,
            session,
        } = confined.as_ref();
        engine.confine(confinement.clone())?;
        if let Some(id) = session {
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

    pub(crate) async fn close(&self, engine: &Engine, session: &SessionId) {
        if matches!(self, Self::Create) {
            return;
        }
        if let Err(error) = engine.release_writer(session).await {
            tracing::warn!(session = %session, error = %error, "the confined session's writer slot was kept");
        }
    }
}
