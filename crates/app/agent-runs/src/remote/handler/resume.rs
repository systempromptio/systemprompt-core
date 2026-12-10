//! Launching the role of a kept `Remote` session again: the session's next
//! turn opens with the owner's messages that no role has seen recorded as
//! its prompt, and the role re-opens the engine session its last turn ran in
//! with the data root and workspace that turn left.
//!
//! A message a re-launch claimed and the messages waiting when a turn ended
//! both start their role here, on the model and effort level the session's
//! start chose (kept on its record), never on a default the start did not
//! ask for, and as the session's agent unless the latest waiting message
//! names another; the latest waiting message that names a `resume_agent`
//! gives the role the agent it continues as once a plan is accepted. The
//! caller's messages the log does not hold yet are appended as the next turn's,
//! and the prompt is then every message the log reads as waiting
//! (`SessionService::waiting_messages`), in log order: a steer the role ended
//! its turn without taking, a message whose launch failed, one a failed
//! re-launch recorded, and the ones this append recorded. A message a role
//! already ran (a retry that raced its first copy) is left out, so a message
//! enters a prompt once. With nothing waiting the call answers `None` and
//! launches nothing.
//!
//! The re-launched role is handed the session's engine changes from its
//! latest baseline on, read from the record here, since a role never reads
//! the record itself, and rebuilds its session from them: its store starts
//! empty. Changes that cannot be read, or that hold no baseline, rebuild
//! nothing, so no role is launched: the call answers [`Unlaunched`] with
//! `StateLost` and its caller ends the session as state lost. A session
//! recorded before its record carried a baseline ends so on its next message;
//! no earlier store is imported (D56).
//!
//! A re-launch that fails answers [`Unlaunched`], which says whether the log
//! holds a message no role ran when it failed.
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
use systemprompt_identifiers::{AgentName, ContextId, ModelId, UserId};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::ai::EffortLevel;
use systemprompt_models::sessions::{
    EngineChangedPayload, ResourceRef, SessionState, TurnIndex, WorkspaceSource,
};

use super::super::error::RemoteStartError;
use super::super::launcher::{RoleLaunch, RoleProcess};
use super::super::owner::SessionOwner;
use super::super::pump::{Waiting, prompt_events, record_unrun, state_lost};
use super::super::workspace::{SessionDirs, leave_changes};
use super::RemoteRunHandler;
use crate::sessions::SessionsError;

pub(super) const HOLD_WAIT: Duration = Duration::from_secs(5);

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
    pub(crate) model: Option<&'a ModelId>,
    pub(crate) effort: Option<&'a EffortLevel>,
    pub(crate) dirs: &'a SessionDirs,
    pub(crate) engine_session: &'a EngineSessionId,
    pub(crate) waiting: &'a [Waiting],
    pub(crate) context: &'a [ResourceRef],
}

#[derive(Debug)]
pub(crate) struct Unlaunched {
    pub(crate) error: RemoteStartError,
    pub(crate) recorded: bool,
}

impl Unlaunched {
    pub(crate) const fn is_state_lost(&self) -> bool {
        matches!(self.error, RemoteStartError::StateLost)
    }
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
    ) -> Result<Option<(TurnIndex, RoleProcess)>, Unlaunched> {
        let launcher = self.admit()?;
        let parts = &self.parts;
        let context_id = resumed.context_id;
        let turn = parts.sessions.next_turn(context_id).await?;
        let fresh: Vec<AgUiEvent> = resumed
            .waiting
            .iter()
            .filter(|waiting| !waiting.recorded)
            .flat_map(|waiting| prompt_events(waiting.message.id.clone(), &waiting.message.text))
            .collect();
        let known = resumed.waiting.iter().any(|waiting| waiting.recorded);
        let unlaunched = |held: bool| {
            move |error: SessionsError| Unlaunched {
                error: error.into(),
                recorded: held,
            }
        };
        let said = if fresh.is_empty() {
            Vec::new()
        } else {
            parts
                .sessions
                .append_owner_events(context_id, turn, fresh)
                .await
                .map_err(unlaunched(known))?
        };
        let waiting = parts
            .sessions
            .waiting_messages(context_id)
            .await
            .map_err(unlaunched(known || !said.is_empty()))?;
        if waiting.is_empty() {
            return Ok(None);
        }
        let texts: Vec<&str> = waiting
            .iter()
            .map(|message| message.text.as_str())
            .collect();
        let prompt = ResourceRef::fold_into(&texts.join("\n\n"), resumed.context);
        let agent = resumed
            .waiting
            .iter()
            .rev()
            .find_map(|waiting| waiting.message.agent.as_ref())
            .unwrap_or(resumed.agent);
        let resume_agent = resumed
            .waiting
            .iter()
            .rev()
            .find_map(|waiting| waiting.message.resume_agent.as_ref());
        let agent_prompt = self.agent_prompt(resumed.owner, agent).await;
        let agent_override = self.agent_override(resumed.owner, agent).await;
        let hook_plugin = parts.targets.hook_plugin(agent);
        let activate: Vec<String> = resumed
            .waiting
            .iter()
            .flat_map(|waiting| waiting.message.activate.iter().cloned())
            .collect();
        let Some(engine_changes) = self.handed_changes(context_id).await else {
            return Err(Unlaunched {
                error: RemoteStartError::StateLost,
                recorded: true,
            });
        };
        let process = launcher
            .start(RoleLaunch {
                context_id,
                owner: resumed.owner,
                agent,
                resume_agent,
                prompt: &prompt,
                model: resumed.model,
                effort: resumed.effort,
                approval: None,
                root: &resumed.dirs.root,
                workspace: &resumed.dirs.workspace,
                data_root: &resumed.dirs.data,
                isolation: parts.config.isolation,
                process: parts.config.process,
                wall_clock: parts.config.wall_clock,
                resume: Some(resumed.engine_session),
                agent_prompt: agent_prompt.as_deref(),
                agent_override: agent_override.as_ref(),
                activate: &activate,
                hook_plugin: hook_plugin.as_ref(),
                engine_changes: Some(&engine_changes),
            })
            .await
            .map_err(|error| Unlaunched {
                error,
                recorded: true,
            })?;
        Ok(Some((turn, process)))
    }

    async fn handed_changes(&self, context_id: &ContextId) -> Option<Vec<EngineChangedPayload>> {
        let changes = self
            .parts
            .sessions
            .engine_changes(context_id)
            .await
            .inspect_err(|error| tracing::warn!(%context_id, %error, "a re-launched role's engine changes could not be read"))
            .ok()?;
        if !changes.first().is_some_and(|change| change.baseline) {
            tracing::warn!(%context_id, "a re-launched role's engine changes hold no baseline");
            return None;
        }
        Some(changes)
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
        let lost = state_lost();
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
