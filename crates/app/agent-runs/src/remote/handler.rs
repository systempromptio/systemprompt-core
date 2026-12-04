//! [`RemoteRunHandler`]: starts a `Remote` session and reports which modes a
//! surface may start.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::Utc;
use systemprompt_governance::policy::ApprovalRepository;
use systemprompt_identifiers::{ContextId, MessageId, UserId};
use systemprompt_models::agui::{
    AgUiEvent, MessageRole, TextMessageContentPayload, TextMessageEndPayload,
    TextMessageStartPayload,
};
use systemprompt_models::sessions::{
    ClientSurface, ExecutionMode, ModeAvailability, ModeAvailabilityReport, ModeUnavailable,
    ResourceRef, SessionProvenance, SessionState, StartRemoteSessionRequest,
    StartRemoteSessionResponse,
};
use systemprompt_traits::BackgroundTasks;
use tokio::sync::mpsc;

use super::availability::mode_report;
use super::config::RemoteRuntimeConfig;
use super::error::RemoteStartError;
use super::launcher::{DynRoleLauncher, RoleLaunch, RoleProcess};
use super::owner::SessionOwner;
use super::pump::{PROMPT_TURN, Pump};
use super::runtime::RemoteSessions;
use super::workspace::{SessionDirs, discard, provision};
use crate::approvals::ApprovalService;
use crate::sessions::{CappedStart, NewSession, SessionService};

const TASK_NAME: &str = "remote_session";

/// What a [`RemoteRunHandler`] is built from.
#[derive(Clone)]
pub struct RemoteRunParts {
    pub config: RemoteRuntimeConfig,
    pub sessions: SessionService,
    pub approvals: ApprovalService,
    pub store: ApprovalRepository,
    pub running: RemoteSessions,
    pub launcher: Option<DynRoleLauncher>,
    pub tasks: BackgroundTasks,
}

impl std::fmt::Debug for RemoteRunParts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteRunParts")
            .field("config", &self.config)
            .field("launcher", &self.launcher.is_some())
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct RemoteRunHandler {
    parts: Arc<RemoteRunParts>,
}

impl std::fmt::Debug for RemoteRunHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.parts.fmt(f)
    }
}

fn prompt_events(context_id: &ContextId, prompt: &str) -> Vec<AgUiEvent> {
    let message_id = MessageId::new(format!("{context_id}-prompt"));
    let now = Utc::now();
    vec![
        AgUiEvent::TextMessageStart {
            timestamp: now,
            payload: TextMessageStartPayload {
                message_id: message_id.clone(),
                role: MessageRole::User,
            },
        },
        AgUiEvent::TextMessageContent {
            timestamp: now,
            payload: TextMessageContentPayload {
                message_id: message_id.clone(),
                delta: prompt.to_owned(),
            },
        },
        AgUiEvent::TextMessageEnd {
            timestamp: now,
            payload: TextMessageEndPayload { message_id },
        },
    ]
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

    fn admit(&self) -> Result<&DynRoleLauncher, RemoteStartError> {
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

    async fn record(
        &self,
        owner: &UserId,
        request: &StartRemoteSessionRequest,
    ) -> Result<(ContextId, SessionDirs, SessionOwner), RemoteStartError> {
        let parts = &self.parts;
        let context_id = ContextId::generate();
        let named = SessionDirs::under(parts.config.session_root(&context_id));
        let held = SessionOwner::hold(&named)?;
        let dirs = match named.settled() {
            Ok(dirs) => dirs,
            Err(error) => {
                discard(&named).await;
                return Err(error.into());
            },
        };
        let started = parts
            .sessions
            .create_capped(
                NewSession {
                    context_id: &context_id,
                    owner,
                    agent: &request.agent,
                    mode: ExecutionMode::Remote,
                    provenance: &SessionProvenance::Instance,
                    isolation: Some(parts.config.isolation),
                    workspace: &request.workspace,
                },
                parts.config.per_user_sessions,
            )
            .await?;
        if let CappedStart::AtLimit { .. } = started {
            discard(&dirs).await;
            return Err(RemoteStartError::UserAtLimit {
                limit: parts.config.per_user_sessions,
            });
        }
        if let Err(error) = provision(&dirs, &request.workspace, &parts.config, &context_id).await {
            self.release_place(&context_id).await;
            discard(&dirs).await;
            return Err(error);
        }
        parts
            .sessions
            .append_next(
                &context_id,
                PROMPT_TURN,
                prompt_events(&context_id, &request.prompt),
            )
            .await?;
        parts
            .sessions
            .update_state(&context_id, SessionState::Running)
            .await?;
        Ok((context_id, dirs, held))
    }

    async fn release_place(&self, context_id: &ContextId) {
        if let Err(error) = self
            .parts
            .sessions
            .update_state(context_id, SessionState::Failed)
            .await
        {
            tracing::warn!(%context_id, %error, "a remote session whose workspace was not provisioned still holds its place under the per-user cap");
        }
    }

    async fn launch(
        &self,
        launcher: &DynRoleLauncher,
        launch: RoleLaunch<'_>,
    ) -> Result<RoleProcess, RemoteStartError> {
        match launcher.start(launch).await {
            Ok(process) => Ok(process),
            Err(error) => {
                self.parts
                    .sessions
                    .update_state(launch.context_id, SessionState::Failed)
                    .await?;
                Err(error)
            },
        }
    }

    #[expect(
        clippy::significant_drop_tightening,
        reason = "the node slot is held from admission until the pump owns it, so concurrent starts cannot pass the per-node cap"
    )]
    pub async fn start(
        &self,
        owner: &UserId,
        request: StartRemoteSessionRequest,
    ) -> Result<StartRemoteSessionResponse, RemoteStartError> {
        let launcher = self.admit()?;
        let parts = &self.parts;
        let slot = parts.running.take_slot()?;
        let (context_id, dirs, held) = self.record(owner, &request).await?;
        let prompt = ResourceRef::fold_into(&request.prompt, &request.context);
        let process = self
            .launch(
                launcher,
                RoleLaunch {
                    context_id: &context_id,
                    owner,
                    agent: &request.agent,
                    prompt: &prompt,
                    root: &dirs.root,
                    workspace: &dirs.workspace,
                    data_root: &dirs.data,
                    isolation: parts.config.isolation,
                    process: parts.config.process,
                    wall_clock: parts.config.wall_clock,
                },
            )
            .await?;
        let (sender, control) = mpsc::unbounded_channel();
        parts.running.register(context_id.clone(), sender);
        let pump = Pump {
            context_id: context_id.clone(),
            owner: owner.clone(),
            sessions: parts.sessions.clone(),
            approvals: parts.approvals.clone(),
            store: parts.store.clone(),
            running: parts.running.clone(),
            control,
            wall_clock: parts.config.wall_clock,
            approval_timeout: parts.config.approval_timeout,
            written_bytes: parts.config.written_bytes,
            dirs,
            workspace: request.workspace,
            slot,
            held,
        };
        parts
            .tasks
            .spawn_cancellable(TASK_NAME, move |cancel| pump.run(process, cancel));
        Ok(StartRemoteSessionResponse {
            context_id,
            mode: ExecutionMode::Remote,
            isolation: parts.config.isolation,
        })
    }
}
