//! A finished turn: the pump releases the session instead of ending it.
//!
//! The role has written `turn_ended` holding no call. Its process is waited
//! for, its leaf removed and its credentials revoked (a role whose credentials
//! were not revoked keeps its data root for the start-up sweep and the session
//! fails, so no live key survives into a resumable state). The engine session
//! is written beside the directories, which are kept. Then, under the
//! record's lock, the record moves to `released` on this node and the pump
//! leaves the registry in the same transaction, so a message sent before the
//! commit is in the pump's channel and one sent after it finds the session
//! released. The `released` marker follows. The channel is drained last:
//! steering that arrived meanwhile re-launches the session at once with that
//! text, a cancel ends it, and nothing else can still be pending.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::engine::SessionId as EngineSessionId;
use systemprompt_models::sessions::{DeviceControl, ResourceRef, SessionState};

use super::super::handler::Relaunch;
use super::super::launcher::{RoleEnd, RoleGuard};
use super::super::workspace::{leave_changes, retain_for_sweep};
use super::Pump;
use super::ending::not_revoked;
use super::streams::Streams;

#[derive(Default)]
struct Drained {
    texts: Vec<String>,
    context: Vec<ResourceRef>,
    cancelled: bool,
}

impl Pump {
    pub(super) async fn release(
        mut self,
        engine_session: EngineSessionId,
        streams: Streams,
        guard: Box<dyn RoleGuard>,
    ) {
        drop(streams);
        if let Err(error) = guard.finish(RoleEnd::Exit).await {
            self.unrevoked(error).await;
            return;
        }
        if let Err(error) =
            tokio::fs::write(self.dirs.engine_session(), engine_session.as_str()).await
        {
            tracing::warn!(context_id = %self.context_id, %error, "a released session's engine session was not written; it ends");
            self.running.unregister(&self.context_id);
            self.end_now(SessionState::Failed).await;
            return;
        }
        let running = self.running.clone();
        let context_id = self.context_id.clone();
        let released = self
            .sessions
            .release(&self.context_id, &self.node_id, || {
                running.unregister(&context_id)
            })
            .await;
        match released {
            Ok(true) => {},
            Ok(false) => {
                tracing::info!(context_id = %self.context_id, "a remote session's turn ended after the session left running");
                self.running.unregister(&self.context_id);
                leave_changes(&self.dirs, &self.workspace, true).await;
                return;
            },
            Err(error) => {
                tracing::warn!(context_id = %self.context_id, %error, "a finished turn was not released; the session ends");
                self.running.unregister(&self.context_id);
                self.end_now(SessionState::Failed).await;
                return;
            },
        }
        if let Err(error) = tokio::fs::write(self.dirs.released_marker(), b"").await {
            tracing::warn!(context_id = %self.context_id, %error, "a released session was not marked; the start-up sweep withdraws it");
        }
        let drained = self.drain();
        tracing::info!(context_id = %self.context_id, turn = self.turn.0, "remote session released");
        self.hand_on(drained);
    }

    fn drain(&mut self) -> Drained {
        let mut drained = Drained::default();
        while let Ok(command) = self.control.try_recv() {
            match command {
                DeviceControl::Steer { text, context } => {
                    drained.texts.push(text);
                    drained.context.extend(context);
                },
                DeviceControl::Cancel => drained.cancelled = true,
                other => {
                    tracing::warn!(context_id = %self.context_id, kind = ?other.kind(), "a command for a released session's ended turn was dropped");
                },
            }
        }
        drained
    }

    fn hand_on(self, drained: Drained) {
        let Self {
            context_id,
            owner,
            grants,
            relauncher,
            held,
            slot,
            ..
        } = self;
        drop(held);
        drop(slot);
        if drained.cancelled {
            relauncher.end_released_detached(context_id, SessionState::Cancelled);
        } else if !drained.texts.is_empty() {
            let message = Relaunch {
                text: drained.texts.join("\n\n"),
                context: drained.context,
                grants,
            };
            relauncher.relaunch_detached(owner, context_id, message);
        }
    }

    async fn unrevoked(self, error: crate::remote::RoleNotRevoked) {
        self.running.unregister(&self.context_id);
        if let Err(append) = self
            .sessions
            .append_next(&self.context_id, self.turn, vec![not_revoked()])
            .await
        {
            tracing::warn!(context_id = %self.context_id, error = %append, "why a released turn failed was not recorded");
        }
        let recorded = self
            .sessions
            .update_state(&self.context_id, SessionState::Failed)
            .await;
        if let Err(update) = &recorded {
            tracing::warn!(context_id = %self.context_id, error = %update, "a remote session whose role was not revoked was not marked failed");
        }
        retain_for_sweep(&self.dirs, Err(error), recorded.is_ok()).await;
    }

    async fn end_now(self, state: SessionState) {
        leave_changes(&self.dirs, &self.workspace, true).await;
        if let Err(error) = self.sessions.update_state(&self.context_id, state).await {
            tracing::warn!(context_id = %self.context_id, %error, "remote session end not recorded");
        }
    }
}
