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
//! log does not hold yet are recorded as the next turn's. A turn whose end
//! cannot be decided or whose re-launch fails ends the session `Failed`,
//! with the messages no role ran recorded and why.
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
use super::ending::{Forwarded, not_revoked, relaunch_failed, turn_unrecorded};
use super::turns::{OwnerMessage, record_unrun};
use crate::sessions::ReleaseDecision;

#[derive(Default)]
struct Pending {
    texts: Vec<String>,
    context: Vec<ResourceRef>,
    unrecorded: Vec<OwnerMessage>,
    cancelled: bool,
}

impl Pending {
    fn of(unabsorbed: Forwarded) -> Self {
        let mut pending = Self::default();
        for (text, context) in unabsorbed {
            pending.texts.push(text);
            pending.context.extend(context);
        }
        pending
    }

    fn drain(&mut self, control: &mut ControlReceiver, context_id: &ContextId) {
        while let Ok(command) = control.try_recv() {
            match command {
                DeviceControl::Steer {
                    message_id,
                    text,
                    context,
                } => {
                    if self.unrecorded.iter().any(|said| said.id == message_id) {
                        continue;
                    }
                    self.texts.push(text.clone());
                    self.unrecorded.push(OwnerMessage {
                        id: message_id,
                        text,
                    });
                    self.context.extend(context);
                },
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
        } else if !self.texts.is_empty() {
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
            self.abandon(pending.unrecorded, turn_unrecorded()).await;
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
                self.end_with_turn(state, &pending.unrecorded).await;
                None
            },
            Ok(None) => {
                self.left_running(pending).await;
                None
            },
            Err(error) => {
                tracing::warn!(context_id = %self.context_id, %error, "a finished turn was not decided; the session ends");
                self.abandon(pending.unrecorded, turn_unrecorded()).await;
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
        record_unrun(&self.sessions, &self.context_id, &pending.unrecorded, None).await;
        leave_changes(&self.dirs, &self.workspace, true).await;
    }

    async fn relaunch(
        &mut self,
        engine_session: &EngineSessionId,
        pending: Pending,
    ) -> Option<RoleProcess> {
        let prompt = ResourceRef::fold_into(&pending.texts.join("\n\n"), &pending.context);
        let resumed = self
            .relauncher
            .relaunch_held(Resumed {
                context_id: &self.context_id,
                owner: &self.owner,
                agent: &self.agent,
                dirs: &self.dirs,
                engine_session,
                prompt: &prompt,
                unrecorded: &pending.unrecorded,
            })
            .await;
        match resumed {
            Ok((turn, process)) => {
                tracing::info!(context_id = %self.context_id, turn = turn.0, "remote session re-launched for the messages waiting at its turn's end");
                self.turn = turn;
                self.forwarded.clear();
                self.cancelled = false;
                Some(process)
            },
            Err(Unlaunched { error, recorded }) => {
                tracing::warn!(context_id = %self.context_id, %error, recorded, "a remote session was not re-launched for the messages waiting at its turn's end");
                let unrecorded = if recorded {
                    Vec::new()
                } else {
                    pending.unrecorded
                };
                self.abandon(unrecorded, relaunch_failed()).await;
                None
            },
        }
    }

    pub(super) fn take_unrun(&mut self, mut texts: Vec<OwnerMessage>) -> Vec<OwnerMessage> {
        self.running.unregister(&self.context_id);
        let mut left = Pending::default();
        left.drain(&mut self.control, &self.context_id);
        texts.append(&mut left.unrecorded);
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
