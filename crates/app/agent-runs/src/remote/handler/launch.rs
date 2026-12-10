//! How a `Remote` session's record and role come to be: the record taken
//! under the per-user cap with the session's provenance and the prompt
//! recorded as the first turn in the same transaction (under the client's key:
//! the owner's start sent again under that key answers the session it already
//! started), the workspace provisioned, the role launched,
//! and the one pump-construction path a start and a re-launch share: the
//! pump reads the control channel its caller registered. A start whose
//! workspace is not provisioned or whose role does not start records a
//! `RUN_ERROR` naming `role_refused`, with a reason its owner may read,
//! before the session is ended `Failed`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{AgentName, ContextId, ModelId, ScheduledJobId, UserId};
use systemprompt_models::ai::EffortLevel;
use systemprompt_models::sessions::{
    AgentOverrideSpec, ExecutionMode, SessionProvenance, SessionState, StartRemoteSessionRequest,
    TurnIndex, WorkspaceSource,
};
use tokio::sync::OwnedSemaphorePermit;

use super::super::error::RemoteStartError;
use super::super::grants::SessionGrants;
use super::super::launcher::{DynRoleLauncher, RoleLaunch, RoleProcess};
use super::super::owner::SessionOwner;
use super::super::pump::{FIRST_TURN, Pump, owner_events, record_unrun, run_error};
use super::super::runtime::ControlReceiver;
use super::super::workspace::{SessionDirs, discard, provision};
use super::{RemoteRunHandler, StartOrigin};
use crate::sessions::{CappedStart, NewSession, Opening, opening_title};

const TASK_NAME: &str = "remote_session";
const ROLE_REFUSED: &str = "role_refused";
const NOT_PREPARED: &str = "the session's workspace could not be prepared";

pub(super) struct PumpSeed {
    pub(super) context_id: ContextId,
    pub(super) owner: UserId,
    pub(super) agent: AgentName,
    pub(super) model: Option<ModelId>,
    pub(super) effort: Option<EffortLevel>,
    pub(super) grants: SessionGrants,
    pub(super) dirs: SessionDirs,
    pub(super) workspace: WorkspaceSource,
    pub(super) slot: OwnedSemaphorePermit,
    pub(super) held: SessionOwner,
    pub(super) turn: TurnIndex,
    pub(super) release_on_turn_end: bool,
    pub(super) schedule: Option<ScheduledJobId>,
}

pub(super) enum Recorded {
    Started(ContextId, SessionDirs, SessionOwner),
    Retried(ContextId),
}

impl RemoteRunHandler {
    pub(super) async fn record(
        &self,
        owner: &UserId,
        (agent, request): (&AgentName, &StartRemoteSessionRequest),
        origin: &StartOrigin,
    ) -> Result<Recorded, RemoteStartError> {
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
        let provenance = match origin {
            StartOrigin::Route => SessionProvenance::Instance,
            StartOrigin::Schedule(schedule_id) => SessionProvenance::Schedule {
                schedule_id: schedule_id.clone(),
            },
        };
        let started = parts
            .sessions
            .create_capped(
                NewSession {
                    context_id: &context_id,
                    owner,
                    agent,
                    mode: ExecutionMode::Remote,
                    provenance: &provenance,
                    isolation: Some(parts.config.isolation),
                    workspace: &request.workspace,
                    node_id: Some(&parts.config.node_id),
                    model: request.model.as_ref(),
                    effort: request.effort.as_ref(),
                },
                parts.config.per_user_sessions,
                Opening {
                    key: &request.message_id,
                    turn: FIRST_TURN,
                    events: owner_events(
                        request.message_id.clone(),
                        &request.prompt,
                        &request.context,
                    ),
                    title: opening_title(&request.prompt),
                },
            )
            .await?;
        match started {
            CappedStart::AtLimit { active } => {
                discard(&dirs).await;
                return Err(RemoteStartError::UserAtLimit {
                    active,
                    limit: parts.config.per_user_sessions,
                });
            },
            CappedStart::Retried(started) => {
                discard(&dirs).await;
                return Ok(Recorded::Retried(started));
            },
            CappedStart::Created | CappedStart::Exists => {},
        }
        if let Err(error) = provision(&dirs, &request.workspace, &parts.config, &context_id).await {
            self.record_refusal(&context_id, &error).await;
            self.release_place(&context_id).await;
            discard(&dirs).await;
            return Err(error);
        }
        parts
            .sessions
            .update_state(&context_id, SessionState::Running)
            .await?;
        Ok(Recorded::Started(context_id, dirs, held))
    }

    pub(super) async fn agent_prompt(&self, owner: &UserId, agent: &AgentName) -> Option<String> {
        match &self.parts.agent_prompt {
            Some(source) => source.agent_prompt(owner, agent).await,
            None => None,
        }
    }

    pub(super) async fn agent_override(
        &self,
        owner: &UserId,
        agent: &AgentName,
    ) -> Option<AgentOverrideSpec> {
        match &self.parts.agent_override {
            Some(source) => source.agent_override(owner, agent).await,
            None => None,
        }
    }

    pub(super) async fn release_place(&self, context_id: &ContextId) {
        if let Err(error) = self
            .parts
            .sessions
            .update_state(context_id, SessionState::Failed)
            .await
        {
            tracing::warn!(%context_id, %error, "a remote session whose workspace was not provisioned still holds its place under the per-user cap");
        }
    }

    pub(super) async fn launch(
        &self,
        launcher: &DynRoleLauncher,
        launch: RoleLaunch<'_>,
    ) -> Result<RoleProcess, RemoteStartError> {
        match launcher.start(launch).await {
            Ok(process) => Ok(process),
            Err(error) => {
                self.record_refusal(launch.context_id, &error).await;
                if let Err(failed) = self
                    .parts
                    .sessions
                    .update_state(launch.context_id, SessionState::Failed)
                    .await
                {
                    tracing::error!(context_id = %launch.context_id, %error, %failed, "a Remote session whose role did not start was not ended failed");
                }
                Err(error)
            },
        }
    }

    async fn record_refusal(&self, context_id: &ContextId, error: &RemoteStartError) {
        let why = run_error(&refusal_reason(error), ROLE_REFUSED);
        record_unrun(&self.parts.sessions, context_id, &[], Some(why)).await;
    }

    pub(super) fn spawn_pump(
        &self,
        process: RoleProcess,
        seed: PumpSeed,
        control: ControlReceiver,
    ) {
        let parts = &self.parts;
        let pump = Pump {
            context_id: seed.context_id,
            owner: seed.owner,
            agent: seed.agent,
            model: seed.model,
            effort: seed.effort,
            sessions: parts.sessions.clone(),
            approvals: parts.approvals.clone(),
            grants: seed.grants,
            store: parts.store.clone(),
            running: parts.running.clone(),
            control,
            targets: parts.targets.clone(),
            wall_clock: parts.config.wall_clock,
            approval_timeout: parts.config.approval_timeout,
            written_bytes: parts.config.written_bytes,
            dirs: seed.dirs,
            workspace: seed.workspace,
            slot: seed.slot,
            held: seed.held,
            node_id: parts.config.node_id.clone(),
            turn: seed.turn,
            forwarded: Vec::new(),
            cancelled: false,
            release_on_turn_end: seed.release_on_turn_end,
            schedule: seed.schedule,
            relauncher: self.clone(),
        };
        parts
            .tasks
            .spawn_cancellable(TASK_NAME, move |cancel| pump.run(process, cancel));
    }
}

fn refusal_reason(error: &RemoteStartError) -> String {
    match error {
        RemoteStartError::Launch(source) => format!("{error}: {source}"),
        RemoteStartError::Io(_) | RemoteStartError::Sessions(_) => NOT_PREPARED.to_owned(),
        other => other.to_string(),
    }
}
