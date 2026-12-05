//! How a re-launch that ran nothing settles: a session with nothing left to
//! run, or whose role failed to start once its message was in the log, goes
//! back to `released` with its directories kept (a failed start records a
//! `RUN_ERROR` naming `role_relaunch_failed`), and the commands that reached
//! a re-launch's reserved channel are recorded rather than dropped.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{DeviceControl, SessionState};

use super::super::error::RemoteStartError;
use super::super::launcher::RoleProcess;
use super::super::pump::{OwnerMessage, record_unrun, run_error};
use super::super::runtime::ControlReceiver;
use super::super::workspace::SessionDirs;
use super::RemoteRunHandler;
use super::launch::PumpSeed;

const RELAUNCH_FAILED: &str =
    "the session's role could not be started for the message; send it again to retry";
const ROLE_RELAUNCH_FAILED: &str = "role_relaunch_failed";

pub(super) enum Resume {
    Launched(RoleProcess, PumpSeed),
    Live,
    Settled,
}

pub(super) struct ResumeFailed {
    pub(super) error: RemoteStartError,
    pub(super) kept: bool,
}

impl From<RemoteStartError> for ResumeFailed {
    fn from(error: RemoteStartError) -> Self {
        Self { error, kept: false }
    }
}

impl RemoteRunHandler {
    pub(super) async fn keep_released(
        &self,
        context_id: &ContextId,
        dirs: &SessionDirs,
        failed: bool,
    ) {
        let sessions = &self.parts.sessions;
        if failed {
            let why = run_error(RELAUNCH_FAILED, ROLE_RELAUNCH_FAILED);
            record_unrun(sessions, context_id, &[], Some(why)).await;
        }
        if let Err(error) = sessions
            .return_released(context_id, &self.parts.config.node_id)
            .await
        {
            tracing::warn!(%context_id, %error, "a session whose re-launch ran nothing was not returned to released");
        }
        if let Err(error) = tokio::fs::write(dirs.released_marker(), b"").await {
            tracing::warn!(%context_id, %error, "a released session was not marked; the start-up sweep withdraws it");
        }
    }

    pub(super) async fn record_unrun_controls(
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
                DeviceControl::Steer {
                    message_id, text, ..
                } => texts.push(OwnerMessage {
                    id: message_id,
                    text,
                }),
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
}
