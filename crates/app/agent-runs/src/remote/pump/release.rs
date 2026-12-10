//! A finished turn: the pump decides under the record's lock what the turn
//! becomes, and re-launches the role itself when messages wait.
//!
//! The role has written `turn_ended` holding no call. Its process is waited
//! for, its leaf removed and its credentials revoked (a role whose
//! credentials were not revoked keeps its data root for the start-up sweep
//! and the session fails, so no live key survives into a resumable state).
//! The engine session is written beside the directories, which are kept.
//! Then, with the record locked, the channel is drained and the decision
//! taken: a cancel the pump forwarded or found ends the session
//! `cancelled`; steers the role never took, or that arrived since, re-launch
//! it; otherwise a route-started session is released on this node and one a
//! schedule started completes. A release or an end leaves the registry in
//! the same transaction, so a message handed over before the commit is seen
//! by the decision and one sent after it finds the session released or
//! ended. A re-launch keeps the registration, the node slot and the
//! directory lock: the same pump starts the role again, re-opening the
//! engine session with those messages as its prompt, and only the ones the
//! log does not hold yet are recorded as the next turn's; when every waiting
//! message turns out to be one a role already ran, the session is released
//! instead. A re-launch whose role fails to start settles as a message's
//! re-launch does (`RemoteRunHandler::keep_released`): the messages no role
//! ran are recorded once with a `RUN_ERROR` naming `role_relaunch_failed`,
//! and the session returns to `released` with its directories kept, so the
//! same message sent again, or the next one, runs them. A turn whose end
//! cannot be decided ends the session `Failed`, with the messages no role
//! ran recorded and why, and so does a re-launch with no engine changes to
//! rebuild the session from (`remote_state_lost`).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;
use systemprompt_identifiers::engine::SessionId as EngineSessionId;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{DeviceControl, ResourceRef, SessionState};

use super::super::handler::{Resumed, Unlaunched};
use super::super::launcher::{RoleEnd, RoleGuard, RoleProcess};
use super::super::runtime::ControlReceiver;
use super::super::workspace::{forget_markers, leave_changes, retain_for_sweep};
use super::Pump;
use super::ending::{Forwarded, not_revoked, state_lost, turn_unrecorded};
use super::turns::{OwnerMessage, Waiting, record_unrun};
use crate::sessions::ReleaseDecision;

#[derive(Default)]
struct Pending {
    waiting: Vec<Waiting>,
    context: Vec<ResourceRef>,
    cancelled: bool,
}

impl Pending {
    fn of(unabsorbed: Forwarded) -> Self {
        let mut pending = Self::default();
        for (message, context) in unabsorbed {
            pending.wait(message, context, true);
        }
        pending
    }

    fn wait(&mut self, message: OwnerMessage, context: Vec<ResourceRef>, recorded: bool) {
        if self
            .waiting
            .iter()
            .any(|waiting| waiting.message.id == message.id)
        {
            return;
        }
        self.waiting.push(Waiting { message, recorded });
        self.context.extend(context);
    }

    fn unrecorded(&self) -> Vec<OwnerMessage> {
        self.waiting
            .iter()
            .filter(|waiting| !waiting.recorded)
            .map(|waiting| waiting.message.clone())
            .collect()
    }

    fn drain(&mut self, control: &mut ControlReceiver, context_id: &ContextId) {
        while let Ok(command) = control.try_recv() {
            match command {
                DeviceControl::Steer {
                    message_id,
                    text,
                    context,
                    activate,
                    agent,
                    resume_agent,
                } => self.wait(
                    OwnerMessage {
                        id: message_id,
                        text,
                        activate,
                        agent,
                        resume_agent,
                    },
                    context,
                    false,
                ),
                DeviceControl::Cancel => self.cancelled = true,
                other => {
                    tracing::warn!(%context_id, kind = ?other.kind(), "a command for a turn that has ended was dropped");
                },
            }
        }
    }

    const fn decide(&self, cancelled: bool, release: bool) -> ReleaseDecision {
        if cancelled || self.cancelled {
            ReleaseDecision::End(SessionState::Cancelled)
        } else if !self.waiting.is_empty() {
            ReleaseDecision::Relaunch
        } else if release {
            ReleaseDecision::Release
        } else {
            ReleaseDecision::End(SessionState::Completed)
        }
    }
}

impl Pump {
    pub(super) async fn turn_over(
        &mut self,
        engine_session: &EngineSessionId,
        unabsorbed: Forwarded,
        guard: Box<dyn RoleGuard>,
    ) -> Option<RoleProcess> {
        if let Err(error) = guard.finish(RoleEnd::Exit).await {
            self.unrevoked(error).await;
            return None;
        }
        let mut pending = Pending::of(unabsorbed);
        if let Err(error) =
            tokio::fs::write(self.dirs.engine_session(), engine_session.as_str()).await
        {
            tracing::warn!(context_id = %self.context_id, %error, "a finished turn's engine session was not written; the session ends");
            self.abandon(pending.unrecorded(), turn_unrecorded()).await;
            return None;
        }
        let (cancelled, release) = (self.cancelled, self.release_on_turn_end);
        let (control, running, context_id) = (&mut self.control, &self.running, &self.context_id);
        let decided = self
            .sessions
            .release(context_id, &self.node_id, || {
                pending.drain(control, context_id);
                let decision = pending.decide(cancelled, release);
                if decision != ReleaseDecision::Relaunch {
                    running.unregister(context_id);
                }
                decision
            })
            .await;
        match decided {
            Ok(Some(ReleaseDecision::Relaunch)) => self.relaunch(engine_session, pending).await,
            Ok(Some(ReleaseDecision::Release)) => {
                if let Err(error) = tokio::fs::write(self.dirs.released_marker(), b"").await {
                    tracing::warn!(context_id = %self.context_id, %error, "a released session was not marked; the start-up sweep withdraws it");
                }
                tracing::info!(context_id = %self.context_id, turn = self.turn.0, "remote session released");
                None
            },
            Ok(Some(ReleaseDecision::End(state))) => {
                self.end_with_turn(state, &pending.unrecorded()).await;
                None
            },
            Ok(None) => {
                self.left_running(pending).await;
                None
            },
            Err(error) => {
                tracing::warn!(context_id = %self.context_id, %error, "a finished turn was not decided; the session ends");
                self.abandon(pending.unrecorded(), turn_unrecorded()).await;
                None
            },
        }
    }

    async fn end_with_turn(&self, state: SessionState, unrecorded: &[OwnerMessage]) {
        record_unrun(&self.sessions, &self.context_id, unrecorded, None).await;
        leave_changes(&self.dirs, &self.workspace, true).await;
        forget_markers(&self.dirs, &self.context_id).await;
        tracing::info!(context_id = %self.context_id, ?state, "remote session ended with its turn");
    }

    async fn left_running(&mut self, mut pending: Pending) {
        tracing::info!(context_id = %self.context_id, "a remote session's turn ended after the session left running");
        self.running.unregister(&self.context_id);
        pending.drain(&mut self.control, &self.context_id);
        let unrun = pending.unrecorded();
        record_unrun(&self.sessions, &self.context_id, &unrun, None).await;
        leave_changes(&self.dirs, &self.workspace, true).await;
    }

    async fn relaunch(
        &mut self,
        engine_session: &EngineSessionId,
        pending: Pending,
    ) -> Option<RoleProcess> {
        let resumed = self
            .relauncher
            .relaunch_held(Resumed {
                context_id: &self.context_id,
                owner: &self.owner,
                agent: &self.agent,
                model: self.model.as_ref(),
                effort: self.effort.as_ref(),
                dirs: &self.dirs,
                engine_session,
                waiting: &pending.waiting,
                context: &pending.context,
            })
            .await;
        match resumed {
            Ok(Some((turn, process))) => {
                tracing::info!(context_id = %self.context_id, turn = turn.0, "remote session re-launched for the messages waiting at its turn's end");
                self.turn = turn;
                self.forwarded.clear();
                self.cancelled = false;
                Some(process)
            },
            Ok(None) => {
                tracing::info!(context_id = %self.context_id, "every message waiting at the turn's end was already run; the session is released");
                self.keep_released(None).await;
                None
            },
            Err(unlaunched) if unlaunched.is_state_lost() => {
                self.abandon(Vec::new(), state_lost()).await;
                None
            },
            Err(Unlaunched { error, recorded }) => {
                tracing::warn!(context_id = %self.context_id, %error, recorded, "a remote session was not re-launched for the messages waiting at its turn's end; it stays released for them");
                let unrun = if recorded {
                    Vec::new()
                } else {
                    pending.unrecorded()
                };
                self.keep_released(Some(&unrun)).await;
                None
            },
        }
    }

    async fn keep_released(&mut self, failed: Option<&[OwnerMessage]>) {
        self.relauncher
            .keep_released(&self.context_id, &self.dirs, failed)
            .await;
        self.running.unregister(&self.context_id);
        self.relauncher
            .record_unrun_controls(&self.context_id, &mut self.control, false)
            .await;
    }

    pub(super) fn take_unrun(&mut self, mut texts: Vec<OwnerMessage>) -> Vec<OwnerMessage> {
        self.running.unregister(&self.context_id);
        let mut left = Pending::default();
        left.drain(&mut self.control, &self.context_id);
        texts.extend(left.unrecorded());
        texts
    }

    async fn abandon(&mut self, unrecorded: Vec<OwnerMessage>, why: AgUiEvent) {
        let texts = self.take_unrun(unrecorded);
        record_unrun(&self.sessions, &self.context_id, &texts, Some(why)).await;
        if let Err(error) = self
            .sessions
            .update_state(&self.context_id, SessionState::Failed)
            .await
        {
            tracing::warn!(context_id = %self.context_id, %error, "remote session end not recorded");
        }
        leave_changes(&self.dirs, &self.workspace, true).await;
        forget_markers(&self.dirs, &self.context_id).await;
    }

    async fn unrevoked(&mut self, error: crate::remote::RoleNotRevoked) {
        let texts = self.take_unrun(Vec::new());
        record_unrun(
            &self.sessions,
            &self.context_id,
            &texts,
            Some(not_revoked()),
        )
        .await;
        let recorded = self
            .sessions
            .update_state(&self.context_id, SessionState::Failed)
            .await;
        if let Err(update) = &recorded {
            tracing::warn!(context_id = %self.context_id, error = %update, "a remote session whose role was not revoked was not marked failed");
        }
        self.tell_schedule("the session's role credentials were not revoked when its turn ended")
            .await;
        retain_for_sweep(&self.dirs, Err(error), recorded.is_ok()).await;
    }
}
