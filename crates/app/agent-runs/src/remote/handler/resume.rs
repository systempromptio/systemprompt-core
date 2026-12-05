//! Launching the role of a kept `Remote` session again: the session's next
//! turn opens with the owner's messages that no role has seen recorded as
//! its prompt, and the role re-opens the engine session its last turn ran in
//! with the data root and workspace that turn left.
//!
//! A message a re-launch claimed and the messages waiting when a turn ended
//! both start their role here; what is recorded is only what the log does
//! not hold yet, since a steer forwarded to a role that ended its turn first
//! was recorded when it was forwarded: `Resumed::unrecorded` is empty when
//! the log already holds the whole prompt, and each message in it is recorded
//! under its own id, which the log holds at most once.
//!
//! A re-launch that fails answers [`Unlaunched`], which says whether the
//! next turn's prompt was recorded before the failure, so its caller records
//! the messages the log does not hold and never records one twice.
//!
//! A message's re-launch first finds what its session kept: the directory
//! held, the data root and workspace present and the engine session named.
//! A session whose state is gone is ended `Failed` with a `RUN_ERROR`
//! naming `remote_state_lost`, and a checkout's changes are left as a patch.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_identifiers::engine::SessionId as EngineSessionId;
use systemprompt_identifiers::{AgentName, ContextId, UserId};
use systemprompt_models::sessions::{REMOTE_STATE_LOST, SessionState, TurnIndex, WorkspaceSource};

use super::super::error::RemoteStartError;
use super::super::launcher::{RoleLaunch, RoleProcess};
use super::super::owner::SessionOwner;
use super::super::pump::{OwnerMessage, prompt_events, record_unrun, run_error};
use super::super::workspace::{SessionDirs, leave_changes};
use super::RemoteRunHandler;
use crate::sessions::SessionsError;

pub(super) const HOLD_WAIT: Duration = Duration::from_secs(5);
const STATE_LOST: &str = "the node that ran this session no longer holds its state";

pub(super) struct Kept {
    pub(super) dirs: SessionDirs,
    pub(super) held: SessionOwner,
    pub(super) engine_session: EngineSessionId,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Resumed<'a> {
    pub(crate) context_id: &'a ContextId,
    pub(crate) owner: &'a UserId,
    pub(crate) agent: &'a AgentName,
    pub(crate) dirs: &'a SessionDirs,
    pub(crate) engine_session: &'a EngineSessionId,
    pub(crate) prompt: &'a str,
    pub(crate) unrecorded: &'a [OwnerMessage],
}

#[derive(Debug)]
pub(crate) struct Unlaunched {
    pub(crate) error: RemoteStartError,
    pub(crate) recorded: bool,
}

impl From<RemoteStartError> for Unlaunched {
    fn from(error: RemoteStartError) -> Self {
        Self {
            error,
            recorded: false,
        }
    }
}

impl From<SessionsError> for Unlaunched {
    fn from(error: SessionsError) -> Self {
        Self::from(RemoteStartError::from(error))
    }
}

pub(super) struct NotResumed {
    pub(super) error: RemoteStartError,
    pub(super) claimed: bool,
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

impl RemoteRunHandler {
    pub(crate) async fn relaunch_held(
        &self,
        resumed: Resumed<'_>,
    ) -> Result<(TurnIndex, RoleProcess), Unlaunched> {
        let launcher = self.admit()?;
        let parts = &self.parts;
        let context_id = resumed.context_id;
        let turn = parts.sessions.next_turn(context_id).await?;
        if !resumed.unrecorded.is_empty() {
            let events = resumed
                .unrecorded
                .iter()
                .flat_map(|message| prompt_events(message.id.clone(), &message.text))
                .collect();
            parts.sessions.append_next(context_id, turn, events).await?;
        }
        let process = self
            .launch(
                launcher,
                RoleLaunch {
                    context_id,
                    owner: resumed.owner,
                    agent: resumed.agent,
                    prompt: resumed.prompt,
                    root: &resumed.dirs.root,
                    workspace: &resumed.dirs.workspace,
                    data_root: &resumed.dirs.data,
                    isolation: parts.config.isolation,
                    process: parts.config.process,
                    wall_clock: parts.config.wall_clock,
                    resume: Some(resumed.engine_session),
                },
            )
            .await
            .map_err(|error| Unlaunched {
                error,
                recorded: true,
            })?;
        Ok((turn, process))
    }

    pub(super) async fn kept(&self, context_id: &ContextId) -> Option<Kept> {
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

    pub(super) async fn lose(&self, context_id: &ContextId, workspace: Option<&WorkspaceSource>) {
        let sessions = &self.parts.sessions;
        let lost = run_error(STATE_LOST, REMOTE_STATE_LOST);
        record_unrun(sessions, context_id, &[], Some(lost)).await;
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
}
