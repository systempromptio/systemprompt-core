//! [`RemoteRunHandler`]: starts a `Remote` session and reports which modes a
//! surface may start. A session started from a route is released when its
//! turn ends; one a schedule started ([`StartOrigin::Schedule`]) records the
//! schedule as its provenance and completes with its turn. Re-launching a
//! released session and ending one are in `relaunch`; launching the role of
//! a kept session again, for a message or for its own pump, is in `resume`.
//! A start's model and effort level are vetted before anything is recorded
//! and kept on the session's record, so every re-launch of the session runs
//! on them again.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_identifiers::{ScheduledJobId, UserId};
use systemprompt_models::sessions::{
    ClientSurface, ExecutionMode, ModeAvailability, ModeAvailabilityReport, ModeUnavailable,
    ResourceRef, StartRemoteSessionRequest, StartRemoteSessionResponse,
};
use systemprompt_traits::BackgroundTasks;

use super::availability::mode_report;
use super::choice::{chosen_agent, vet_effort, vet_model};
use super::config::RemoteRuntimeConfig;
use super::error::RemoteStartError;
use super::grants::SessionGrants;
use super::launcher::{DynAgentOverrideSource, DynAgentPromptSource, DynRoleLauncher, RoleLaunch};
use super::pump::FIRST_TURN;
use super::runtime::RemoteSessions;
use super::targets::HeldTargets;
use crate::approvals::ApprovalService;
use crate::schedules::ScheduledSessionNotices;
use crate::sessions::SessionService;

mod launch;
mod relaunch;
mod resume;
mod settle;
use launch::{PumpSeed, Recorded};
pub use relaunch::Relaunch;
pub(crate) use resume::{Resumed, Unlaunched};

/// Who started a `Remote` session: a person through a route, or one of
/// their schedules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartOrigin {
    Route,
    Schedule(ScheduledJobId),
}

/// What a [`RemoteRunHandler`] is built from.
#[derive(Clone)]
pub struct RemoteRunParts {
    pub config: RemoteRuntimeConfig,
    pub sessions: SessionService,
    pub approvals: ApprovalService,
    pub store: ApprovalRepository,
    pub running: RemoteSessions,
    pub launcher: Option<DynRoleLauncher>,
    pub targets: HeldTargets,
    pub tasks: BackgroundTasks,
    pub schedule_notices: Option<ScheduledSessionNotices>,
    pub agent_prompt: Option<DynAgentPromptSource>,
    pub agent_override: Option<DynAgentOverrideSource>,
}

impl std::fmt::Debug for RemoteRunParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteRunParts")
            .field("config", &self.config)
            .field("launcher", &self.launcher.is_some())
            .field("agent_prompt", &self.agent_prompt.is_some())
            .field("agent_override", &self.agent_override.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct RemoteRunHandler {
    pub(super) parts: Arc<RemoteRunParts>,
}

impl std::fmt::Debug for RemoteRunHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.parts.fmt(f)
    }
}

impl RemoteRunHandler {
    #[must_use]
    pub fn new(parts: RemoteRunParts) -> Self {
        Self {
            parts: Arc::new(parts),
        }
    }

    #[must_use]
    pub fn config(&self) -> &RemoteRuntimeConfig {
        &self.parts.config
    }

    #[must_use]
    pub fn remote_availability(&self) -> ModeAvailability {
        if !self.parts.config.enabled {
            return ModeAvailability::Unavailable {
                reason: ModeUnavailable::NotEnabledOnThisInstance,
            };
        }
        self.parts.launcher.as_ref().map_or(
            ModeAvailability::Unavailable {
                reason: ModeUnavailable::NoSandboxBackend,
            },
            |launcher| launcher.isolation(self.parts.config.isolation),
        )
    }

    #[must_use]
    pub fn modes(&self, surface: ClientSurface) -> ModeAvailabilityReport {
        mode_report(
            surface,
            &self.parts.config.modes,
            self.remote_availability(),
        )
    }

    pub(super) fn admit(&self) -> Result<&DynRoleLauncher, RemoteStartError> {
        let config = &self.parts.config;
        if !config.enabled {
            return Err(RemoteStartError::ModeUnavailable(
                ModeUnavailable::NotEnabledOnThisInstance,
            ));
        }
        if !config.modes.allows(ExecutionMode::Remote) {
            return Err(RemoteStartError::ModeUnavailable(
                ModeUnavailable::DisabledByInstance,
            ));
        }
        let launcher = self
            .parts
            .launcher
            .as_ref()
            .ok_or(RemoteStartError::RuntimeUnavailable)?;
        if let ModeAvailability::Unavailable { reason } = launcher.isolation(config.isolation) {
            return Err(RemoteStartError::IsolationUnavailable {
                isolation: config.isolation,
                reason,
            });
        }
        Ok(launcher)
    }

    pub async fn start(
        &self,
        owner: &UserId,
        mut request: StartRemoteSessionRequest,
        grants: SessionGrants,
        origin: StartOrigin,
    ) -> Result<StartRemoteSessionResponse, RemoteStartError> {
        request.model = vet_model(request.model.take())?;
        request.effort = vet_effort(request.effort.take())?;
        let agent = chosen_agent(request.agent.take());
        let launcher = self.admit()?;
        let parts = &self.parts;
        let slot = parts.running.take_slot()?;
        let (context_id, dirs, held) = match self.record(owner, (&agent, &request), &origin).await?
        {
            Recorded::Started(context_id, dirs, held) => (context_id, dirs, held),
            Recorded::Retried(context_id) => {
                return Ok(StartRemoteSessionResponse {
                    context_id,
                    mode: ExecutionMode::Remote,
                    isolation: parts.config.isolation,
                });
            },
        };
        let prompt = ResourceRef::fold_into(&request.prompt, &request.context);
        let agent_prompt = self.agent_prompt(owner, &agent).await;
        let agent_override = self.agent_override(owner, &agent).await;
        let hook_plugin = parts.targets.hook_plugin(&agent);
        let process = self
            .launch(
                launcher,
                RoleLaunch {
                    context_id: &context_id,
                    owner,
                    agent: &agent,
                    resume_agent: request.resume_agent.as_ref(),
                    prompt: &prompt,
                    model: request.model.as_ref(),
                    effort: request.effort.as_ref(),
                    approval: request.approval,
                    root: &dirs.root,
                    workspace: &dirs.workspace,
                    data_root: &dirs.data,
                    isolation: parts.config.isolation,
                    process: parts.config.process,
                    wall_clock: parts.config.wall_clock,
                    resume: None,
                    engine_changes: None,
                    agent_prompt: agent_prompt.as_deref(),
                    agent_override: agent_override.as_ref(),
                    activate: &request.activate,
                    hook_plugin: hook_plugin.as_ref(),
                },
            )
            .await?;
        let control = parts.running.register(context_id.clone());
        self.spawn_pump(
            process,
            PumpSeed {
                context_id: context_id.clone(),
                owner: owner.clone(),
                agent,
                model: request.model,
                effort: request.effort,
                grants,
                dirs,
                workspace: request.workspace,
                slot,
                held,
                turn: FIRST_TURN,
                release_on_turn_end: origin == StartOrigin::Route,
                schedule: match &origin {
                    StartOrigin::Schedule(schedule) => Some(schedule.clone()),
                    StartOrigin::Route => None,
                },
            },
            control,
        );
        Ok(StartRemoteSessionResponse {
            context_id,
            mode: ExecutionMode::Remote,
            isolation: parts.config.isolation,
        })
    }
}
