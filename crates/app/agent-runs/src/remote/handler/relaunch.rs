//! A released `Remote` session's next message, and its end.
//!
//! [`RemoteRunHandler::relaunch`] starts the session's role again on the
//! node that keeps its state: it takes a node slot, claims the record back
//! from `released` within the per-user cap, holds the session's directory,
//! records the message as the next turn's prompt and launches the role
//! re-opening the engine session its last turn ran in, with the data root
//! and workspace that turn left. A message that loses the claim to another
//! message's re-launch is parked for that re-launch's pump. A session whose
//! directories or engine session are gone is ended `Failed` with a
//! `RUN_ERROR` naming `remote_state_lost`; it is never started blank under
//! its old context. A message on another node is refused and the session
//! stays released. A re-launch that fails after its claim records the
//! session `Failed`, so it never holds a place under the cap with no role.
//!
//! [`RemoteRunHandler::end_released`] ends a released session (cancel, or the
//! retention sweep): the record leaves `released` first, so no re-launch can
//! claim it, then a checkout's changes are left as a patch and the
//! directories are removed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_identifiers::engine::SessionId as EngineSessionId;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::agui::{AgUiEvent, RunErrorPayload};
use systemprompt_models::sessions::{
    DeviceControl, REMOTE_STATE_LOST, ResourceRef, SessionState, WorkspaceSource,
};
use tokio::sync::OwnedSemaphorePermit;

use super::super::error::RemoteStartError;
use super::super::grants::SessionGrants;
use super::super::launcher::{DynRoleLauncher, RoleLaunch};
use super::super::owner::SessionOwner;
use super::super::pump::prompt_events;
use super::super::workspace::{SessionDirs, leave_changes};
use super::RemoteRunHandler;
use super::launch::PumpSeed;
use crate::sessions::{ClaimedRecord, RelaunchClaim};

const RELAUNCH_TASK: &str = "remote_session_relaunch";
const END_TASK: &str = "remote_session_end";
const HOLD_WAIT: Duration = Duration::from_secs(5);

/// The message a released session is re-launched with.
#[derive(Debug, Clone)]
pub struct Relaunch {
    pub text: String,
    pub context: Vec<ResourceRef>,
    pub grants: SessionGrants,
}

struct Kept {
    dirs: SessionDirs,
    held: SessionOwner,
    engine_session: EngineSessionId,
}

impl RemoteRunHandler {
    pub async fn relaunch(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        message: Relaunch,
    ) -> Result<(), RemoteStartError> {
        let launcher = self.admit()?;
        let parts = &self.parts;
        let slot = parts.running.take_slot()?;
        let claimed = match parts
            .sessions
            .claim_relaunch(
                context_id,
                owner,
                &parts.config.node_id,
                parts.config.per_user_sessions,
            )
            .await?
        {
            RelaunchClaim::Claimed(claimed) => claimed,
            RelaunchClaim::AtLimit { active } => {
                return Err(RemoteStartError::UserAtLimit {
                    active,
                    limit: parts.config.per_user_sessions,
                });
            },
            RelaunchClaim::NotReleased { live: true } => {
                parts.running.deliver_or_park(
                    context_id,
                    DeviceControl::Steer {
                        text: message.text,
                        context: message.context,
                    },
                );
                return Ok(());
            },
            RelaunchClaim::NotReleased { live: false } => {
                return Err(RemoteStartError::NotRunning);
            },
            RelaunchClaim::OtherNode => return Err(RemoteStartError::OtherNode),
        };
        let started = self
            .relaunch_claimed(launcher, owner, context_id, slot, claimed, message)
            .await;
        if started.is_err() {
            parts.running.drop_parked(context_id);
            self.release_place(context_id).await;
        }
        started
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one claimed re-launch: the launcher, the session, the node slot, the claimed record and the message are each a distinct input"
    )]
    async fn relaunch_claimed(
        &self,
        launcher: &DynRoleLauncher,
        owner: &UserId,
        context_id: &ContextId,
        slot: OwnedSemaphorePermit,
        claimed: ClaimedRecord,
        message: Relaunch,
    ) -> Result<(), RemoteStartError> {
        let parts = &self.parts;
        let Ok(workspace) = serde_json::from_value::<WorkspaceSource>(claimed.workspace) else {
            self.lose(context_id, None).await;
            return Err(RemoteStartError::StateLost);
        };
        let Some(kept) = self.kept(context_id).await else {
            self.lose(context_id, Some(&workspace)).await;
            return Err(RemoteStartError::StateLost);
        };
        let turn = parts.sessions.next_turn(context_id).await?;
        parts
            .sessions
            .append_next(
                context_id,
                turn,
                prompt_events(context_id, turn, 0, &message.text),
            )
            .await?;
        let prompt = ResourceRef::fold_into(&message.text, &message.context);
        let process = self
            .launch(
                launcher,
                RoleLaunch {
                    context_id,
                    owner,
                    agent: &claimed.agent,
                    prompt: &prompt,
                    root: &kept.dirs.root,
                    workspace: &kept.dirs.workspace,
                    data_root: &kept.dirs.data,
                    isolation: parts.config.isolation,
                    process: parts.config.process,
                    wall_clock: parts.config.wall_clock,
                    resume: Some(&kept.engine_session),
                },
            )
            .await?;
        self.spawn_pump(
            process,
            PumpSeed {
                context_id: context_id.clone(),
                owner: owner.clone(),
                grants: message.grants,
                dirs: kept.dirs,
                workspace,
                slot,
                held: kept.held,
                turn,
                release_on_turn_end: true,
            },
        );
        Ok(())
    }

    async fn kept(&self, context_id: &ContextId) -> Option<Kept> {
        let named = SessionDirs::under(self.parts.config.session_root(context_id));
        let held = SessionOwner::hold_within(&named, HOLD_WAIT)
            .await
            .inspect_err(|error| tracing::warn!(%context_id, %error, "a released session's directory could not be held"))
            .ok()?;
        let dirs = named.settled().ok()?;
        for path in [&dirs.data, &dirs.workspace] {
            if !tokio::fs::try_exists(path).await.unwrap_or(false) {
                tracing::warn!(%context_id, path = %path.display(), "a released session's kept directory is gone");
                return None;
            }
        }
        let recorded = tokio::fs::read_to_string(dirs.engine_session())
            .await
            .ok()?;
        let engine_session = EngineSessionId::parse(recorded.trim()).ok()?;
        if let Err(error) = tokio::fs::remove_file(dirs.released_marker()).await {
            tracing::debug!(%context_id, %error, "a re-launched session's released marker was not removed");
        }
        Some(Kept {
            dirs,
            held,
            engine_session,
        })
    }

    async fn lose(&self, context_id: &ContextId, workspace: Option<&WorkspaceSource>) {
        let sessions = &self.parts.sessions;
        let lost = AgUiEvent::RunError {
            timestamp: chrono::Utc::now(),
            payload: RunErrorPayload {
                message: "the node that ran this session no longer holds its state".to_owned(),
                code: Some(REMOTE_STATE_LOST.to_owned()),
            },
        };
        let recorded = match sessions.next_turn(context_id).await {
            Ok(turn) => sessions
                .append_next(context_id, turn, vec![lost])
                .await
                .map(drop),
            Err(error) => Err(error),
        };
        if let Err(error) = recorded {
            tracing::warn!(%context_id, %error, "why a released session could not resume was not recorded");
        }
        if let Err(error) = sessions
            .update_state(context_id, SessionState::Failed)
            .await
        {
            tracing::warn!(%context_id, %error, "a released session that lost its state was not marked failed");
        }
        if let Some(workspace) = workspace {
            let dirs = SessionDirs::under(self.parts.config.session_root(context_id));
            leave_changes(&dirs, workspace, true).await;
        }
    }

    pub async fn end_released(
        &self,
        context_id: &ContextId,
        state: SessionState,
    ) -> Result<bool, RemoteStartError> {
        let Some(workspace) = self.parts.sessions.end_released(context_id, state).await? else {
            return Ok(false);
        };
        let named = SessionDirs::under(self.parts.config.session_root(context_id));
        let held = SessionOwner::hold_within(&named, HOLD_WAIT).await?;
        match serde_json::from_value::<WorkspaceSource>(workspace) {
            Ok(source) => leave_changes(&named, &source, true).await,
            Err(error) => {
                tracing::warn!(%context_id, %error, "an ended session's workspace source is unreadable; its directories are removed without a patch");
                leave_changes(&named, &WorkspaceSource::None, true).await;
            },
        }
        for marker in [named.released_marker(), named.engine_session()] {
            if let Err(error) = tokio::fs::remove_file(&marker).await
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%context_id, %error, "an ended session's marker was not removed");
            }
        }
        drop(held);
        Ok(true)
    }

    pub(crate) fn relaunch_detached(
        &self,
        owner: UserId,
        context_id: ContextId,
        message: Relaunch,
    ) {
        let handler = self.clone();
        let task: std::pin::Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(async move {
            if let Err(error) = handler.relaunch(&owner, &context_id, message).await {
                tracing::warn!(%context_id, %error, "a message that arrived as the turn ended did not re-launch the session");
            }
        });
        self.parts.tasks.spawn(RELAUNCH_TASK, task);
    }

    pub(crate) fn end_released_detached(&self, context_id: ContextId, state: SessionState) {
        let handler = self.clone();
        let task: std::pin::Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(async move {
            if let Err(error) = handler.end_released(&context_id, state).await {
                tracing::warn!(%context_id, %error, "a released session was not ended");
            }
        });
        self.parts.tasks.spawn(END_TASK, task);
    }
}
