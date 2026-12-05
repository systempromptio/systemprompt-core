//! A released `Remote` session's next message, and its end.
//!
//! [`RemoteRunHandler::relaunch`] starts the session's role again on the
//! node that keeps its state. It holds the session's re-launch gate
//! throughout, so two messages for one released session never both
//! re-launch it: it reserves the session's control channel (a session that
//! already has one is live, and the call answers `false` so its caller
//! sends the message there), takes a node slot, claims the record back from
//! `released` within the per-user cap, holds the session's directory and
//! launches the role with the message as the next turn's prompt (`resume`).
//! A message sent once the claim commits waits in the reserved channel for
//! the new pump. A session whose directories or engine session are gone is
//! ended `Failed` with a `RUN_ERROR` naming `remote_state_lost`; it is
//! never started blank under its old context. A message on another node is
//! refused and the session stays released. A re-launch that fails after its
//! claim records the session `Failed`, removes the kept directories and
//! records the messages that reached its channel as the owner's, so it never
//! holds a place under the cap with no role and nothing it accepted vanishes;
//! a cancel that reached the channel ends the session `cancelled` instead.
//!
//! [`RemoteRunHandler::cancel_released`] ends a released session for its
//! owner under the same gate, and [`RemoteRunHandler::end_released`] ends
//! one for the retention sweep: the record leaves `released` first, so no
//! re-launch can claim it, then a checkout's changes are left as a patch and
//! the directories are removed. Either answers `false` when the session is
//! no longer released.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::sessions::{DeviceControl, ResourceRef, SessionState, WorkspaceSource};
use tokio::sync::OwnedSemaphorePermit;

use super::super::error::RemoteStartError;
use super::super::grants::SessionGrants;
use super::super::launcher::RoleProcess;
use super::super::owner::SessionOwner;
use super::super::pump::record_unrun;
use super::super::runtime::ControlReceiver;
use super::super::workspace::{SessionDirs, forget_markers, leave_changes};
use super::RemoteRunHandler;
use super::launch::PumpSeed;
use super::resume::{HOLD_WAIT, Resumed, Unlaunched};
use crate::sessions::{ClaimedRecord, RelaunchClaim, SessionsError};

/// The message a released session is re-launched with.
#[derive(Debug, Clone)]
pub struct Relaunch {
    pub text: String,
    pub context: Vec<ResourceRef>,
    pub grants: SessionGrants,
}

struct NotResumed {
    error: RemoteStartError,
    claimed: bool,
}

impl From<RemoteStartError> for NotResumed {
    fn from(error: RemoteStartError) -> Self {
        Self {
            error,
            claimed: false,
        }
    }
}

impl From<SessionsError> for NotResumed {
    fn from(error: SessionsError) -> Self {
        Self::from(RemoteStartError::from(error))
    }
}

#[derive(Clone, Copy)]
struct Request<'a> {
    owner: &'a UserId,
    context_id: &'a ContextId,
    message: &'a Relaunch,
}

impl RemoteRunHandler {
    pub async fn relaunch(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        message: Relaunch,
    ) -> Result<bool, RemoteStartError> {
        self.admit()?;
        let gate = self.parts.running.gate(context_id).await;
        let request = Request {
            owner,
            context_id,
            message: &message,
        };
        let placed = self.relaunch_gated(request).await;
        drop(gate);
        placed
    }

    async fn relaunch_gated(&self, request: Request<'_>) -> Result<bool, RemoteStartError> {
        let running = &self.parts.running;
        let context_id = request.context_id;
        let Some(control) = running.reserve(context_id) else {
            return Ok(false);
        };
        match self.claim_and_resume(request).await {
            Ok(Some((process, seed))) => {
                self.spawn_pump(process, seed, control);
                Ok(true)
            },
            Ok(None) => {
                running.unregister(context_id);
                Ok(false)
            },
            Err(NotResumed { error, claimed }) => {
                running.unregister(context_id);
                self.record_unrun_controls(context_id, control, claimed)
                    .await;
                Err(error)
            },
        }
    }

    async fn claim_and_resume(
        &self,
        request: Request<'_>,
    ) -> Result<Option<(RoleProcess, PumpSeed)>, NotResumed> {
        let parts = &self.parts;
        let context_id = request.context_id;
        let slot = parts.running.take_slot()?;
        let claimed = match parts
            .sessions
            .claim_relaunch(
                context_id,
                request.owner,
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
                }
                .into());
            },
            RelaunchClaim::NotReleased { live: true } => return Ok(None),
            RelaunchClaim::NotReleased { live: false } => {
                return Err(RemoteStartError::NotRunning.into());
            },
            RelaunchClaim::OtherNode => return Err(RemoteStartError::OtherNode.into()),
        };
        match self.resume_claimed(request, slot, claimed).await {
            Ok(resumed) => Ok(Some(resumed)),
            Err(error) => {
                self.release_place(context_id).await;
                Err(NotResumed {
                    error,
                    claimed: true,
                })
            },
        }
    }

    async fn resume_claimed(
        &self,
        request: Request<'_>,
        slot: OwnedSemaphorePermit,
        claimed: ClaimedRecord,
    ) -> Result<(RoleProcess, PumpSeed), RemoteStartError> {
        let Request {
            owner,
            context_id,
            message,
        } = request;
        let Ok(workspace) = serde_json::from_value::<WorkspaceSource>(claimed.workspace) else {
            self.lose(context_id, None).await;
            return Err(RemoteStartError::StateLost);
        };
        let Some(kept) = self.kept(context_id).await else {
            self.lose(context_id, Some(&workspace)).await;
            return Err(RemoteStartError::StateLost);
        };
        let prompt = ResourceRef::fold_into(&message.text, &message.context);
        let launched = self
            .relaunch_held(Resumed {
                context_id,
                owner,
                agent: &claimed.agent,
                dirs: &kept.dirs,
                engine_session: &kept.engine_session,
                prompt: &prompt,
                unrecorded: &message.text,
            })
            .await;
        let (turn, process) = match launched {
            Ok(launched) => launched,
            Err(Unlaunched { error, .. }) => {
                leave_changes(&kept.dirs, &workspace, true).await;
                forget_markers(&kept.dirs, context_id).await;
                return Err(error);
            },
        };
        let seed = PumpSeed {
            context_id: context_id.clone(),
            owner: owner.clone(),
            agent: claimed.agent,
            grants: message.grants.clone(),
            dirs: kept.dirs,
            workspace,
            slot,
            held: kept.held,
            turn,
            release_on_turn_end: true,
            schedule: None,
        };
        Ok((process, seed))
    }

    async fn record_unrun_controls(
        &self,
        context_id: &ContextId,
        mut control: ControlReceiver,
        claimed: bool,
    ) {
        control.close();
        let mut texts = Vec::new();
        let mut cancelled = false;
        while let Ok(command) = control.try_recv() {
            match command {
                DeviceControl::Steer { text, .. } => texts.push(text),
                DeviceControl::Cancel => cancelled = true,
                other => {
                    tracing::warn!(%context_id, kind = ?other.kind(), "a command for a session whose re-launch failed was dropped");
                },
            }
        }
        if !texts.is_empty() {
            tracing::warn!(%context_id, messages = texts.len(), "messages sent to a session whose re-launch failed are recorded unrun");
            record_unrun(&self.parts.sessions, context_id, &texts, None).await;
        }
        if cancelled {
            self.cancel_unlaunched(context_id, claimed).await;
        }
    }

    async fn cancel_unlaunched(&self, context_id: &ContextId, claimed: bool) {
        tracing::info!(%context_id, "a cancel sent to a session whose re-launch failed ends it cancelled");
        let ended = match self.end_released(context_id, SessionState::Cancelled).await {
            Ok(true) => Ok(()),
            Ok(false) if !claimed => Ok(()),
            Ok(false) => self
                .parts
                .sessions
                .update_state(context_id, SessionState::Cancelled)
                .await
                .map_err(RemoteStartError::from),
            Err(error) => Err(error),
        };
        if let Err(error) = ended {
            tracing::warn!(%context_id, %error, "a cancel for a session whose re-launch failed was not recorded");
        }
    }

    pub async fn cancel_released(&self, context_id: &ContextId) -> Result<bool, RemoteStartError> {
        let gate = self.parts.running.gate(context_id).await;
        let ended = self.end_released(context_id, SessionState::Cancelled).await;
        drop(gate);
        ended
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
        forget_markers(&named, context_id).await;
        drop(held);
        Ok(true)
    }
}
