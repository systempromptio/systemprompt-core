//! What a `Remote` role leaves behind when the server stops before the
//! role is finished, and the start-up sweep that withdraws it.
//!
//! A role's PAT is bound to its session's own purpose,
//! [`role_purpose`] (`remote-session:<context id>`), and its data root
//! exists only while it runs: the pump removes it when the role ends. The
//! process running a session holds its [`SessionOwner`] lock from before the
//! data root exists until after it is removed. A session directory under this
//! node's sessions root that holds a data root while no live process holds
//! its lock therefore names a role whose instance stopped before the role was
//! finished; the sweep takes the lock itself and keeps it while it withdraws
//! the session, so a session another process (or this one) is running is
//! never taken for abandoned, whatever any clock says.
//! The sweep first kills and removes the session's leftover cgroup leaves
//! (`role_cgroup_leaf` and the checkout's `checkout_cgroup_leaf`) through the
//! caller's `leftover`, then revokes every
//! key issued for that session's purpose (and ends the gateway session bound
//! to it), records the session `Failed` unless the pump already recorded how
//! it ended (the `ended` marker beside a data root kept because the pump's own
//! revocation failed), and removes the data root. The
//! sessions root is the node's own, so the sweep never touches a session
//! another node is running.
//!
//! A session directory with a `released` marker belongs to a released session
//! whose state is kept for its next message: it is left as it is while its
//! record is still `released` (or cannot be read). A marker whose record has
//! left `released` without a role (a re-launch the server stopped in the
//! middle of) is withdrawn as abandoned, and the marker goes with it.
//!
//! Every session directory no live process holds, abandoned or finished, then
//! has its workspace and `base` removed (`clear_leftovers`): a checkout
//! whose changes were never left gets one more attempt at its patch first.
//! Only the lock and the patch stay. The count returned is the abandoned
//! roles withdrawn.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{SessionState, role_purpose};

use super::config::RemoteRuntimeConfig;
use super::owner::{SessionLiveness, SessionOwner};
use super::workspace::{SessionDirs, clear_leftovers};
use crate::credentials::RunCredentialService;
use crate::sessions::SessionService;

#[must_use]
pub fn role_cgroup_leaf(context_id: &ContextId) -> String {
    format!("remote-session-{context_id}")
}

#[must_use]
pub fn checkout_cgroup_leaf(context_id: &ContextId) -> String {
    format!("{}-checkout", role_cgroup_leaf(context_id))
}

fn remove_leaves<F>(context_id: &ContextId, leftover: &F)
where
    F: Fn(&str) -> std::io::Result<bool>,
{
    for leaf in [
        role_cgroup_leaf(context_id),
        checkout_cgroup_leaf(context_id),
    ] {
        match leftover(&leaf) {
            Ok(true) => {
                tracing::info!(%context_id, leaf, "an abandoned remote session's cgroup leaf was killed and removed");
            },
            Ok(false) => {},
            Err(error) => {
                tracing::warn!(%context_id, leaf, %error, "an abandoned remote session's cgroup leaf was not removed");
            },
        }
    }
}

struct Unheld {
    context_id: ContextId,
    dirs: SessionDirs,
    abandoned: bool,
    released: bool,
    _owner: SessionOwner,
}

async fn unheld(config: &RemoteRuntimeConfig) -> std::io::Result<Vec<Unheld>> {
    let mut entries = match tokio::fs::read_dir(&config.sessions_root).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Ok(context_id) = ContextId::try_new(name) else {
            continue;
        };
        if !entry.file_type().await?.is_dir() {
            continue;
        }
        let dirs = SessionDirs::under(entry.path());
        if let SessionLiveness::Free(owner) = SessionOwner::probe(&dirs)? {
            let released = tokio::fs::try_exists(dirs.released_marker()).await?;
            let abandoned = !released && tokio::fs::try_exists(&dirs.data).await?;
            found.push(Unheld {
                context_id,
                dirs,
                abandoned,
                released,
                _owner: owner,
            });
        }
    }
    Ok(found)
}

pub async fn sweep_abandoned<F>(
    config: &RemoteRuntimeConfig,
    sessions: &SessionService,
    credentials: &RunCredentialService,
    leftover: F,
) -> std::io::Result<usize>
where
    F: Fn(&str) -> std::io::Result<bool> + Send + Sync,
{
    let found = unheld(config).await?;
    let mut withdrawn = 0;
    for session in &found {
        let stale = session.released && !still_released(sessions, &session.context_id).await;
        if session.released && !stale {
            tracing::debug!(context_id = %session.context_id, "a released remote session's state is kept");
            continue;
        }
        if stale {
            remove_markers(&session.dirs).await;
        }
        if session.abandoned || stale {
            withdrawn += 1;
            if !withdraw_role(
                &session.context_id,
                &session.dirs,
                sessions,
                credentials,
                &leftover,
            )
            .await?
            {
                continue;
            }
        }
        match clear_leftovers(&session.dirs).await {
            Ok(true) => {
                tracing::info!(context_id = %session.context_id, "a finished remote session's workspace was removed");
            },
            Ok(false) => {},
            Err(error) => {
                tracing::warn!(context_id = %session.context_id, %error, "a finished remote session's workspace was not removed");
            },
        }
    }
    Ok(withdrawn)
}

async fn still_released(sessions: &SessionService, context_id: &ContextId) -> bool {
    match sessions.record_state(context_id).await {
        Ok(state) => state == Some(SessionState::Released),
        Err(error) => {
            tracing::warn!(%context_id, %error, "a released session's record could not be read; its state is kept");
            true
        },
    }
}

async fn remove_markers(dirs: &SessionDirs) {
    for marker in [dirs.released_marker(), dirs.engine_session()] {
        if let Err(error) = tokio::fs::remove_file(&marker).await
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(root = %dirs.root.display(), %error, "a stale released marker was not removed");
        }
    }
}

async fn withdraw_role<F>(
    context_id: &ContextId,
    dirs: &SessionDirs,
    sessions: &SessionService,
    credentials: &RunCredentialService,
    leftover: &F,
) -> std::io::Result<bool>
where
    F: Fn(&str) -> std::io::Result<bool> + Sync,
{
    remove_leaves(context_id, leftover);
    match credentials.revoke_purpose(&role_purpose(context_id)).await {
        Ok(revoked) => {
            tracing::info!(%context_id, revoked, "an abandoned remote role's credentials were revoked");
        },
        Err(error) => {
            tracing::warn!(%context_id, %error, "an abandoned remote role's credentials were not revoked");
            return Ok(false);
        },
    }
    let ended = tokio::fs::try_exists(dirs.ended_marker()).await?;
    if !ended
        && let Err(error) = sessions
            .update_state(context_id, SessionState::Failed)
            .await
    {
        tracing::warn!(%context_id, %error, "an abandoned remote session was not marked failed");
    }
    if let Err(error) = tokio::fs::remove_dir_all(&dirs.data).await {
        tracing::warn!(%context_id, %error, "an abandoned remote role's data root was not removed");
        return Ok(false);
    }
    if ended && let Err(error) = tokio::fs::remove_file(dirs.ended_marker()).await {
        tracing::debug!(%context_id, %error, "a swept session's end marker was not removed");
    }
    Ok(true)
}
