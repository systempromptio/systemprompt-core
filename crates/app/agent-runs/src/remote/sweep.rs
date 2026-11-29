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
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::{SessionState, role_purpose};

use super::config::RemoteRuntimeConfig;
use super::owner::{SessionLiveness, SessionOwner};
use super::workspace::SessionDirs;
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

async fn abandoned(
    config: &RemoteRuntimeConfig,
) -> std::io::Result<Vec<(ContextId, SessionDirs, SessionOwner)>> {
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
        let dirs = SessionDirs::under(entry.path());
        if !tokio::fs::try_exists(&dirs.data).await? {
            continue;
        }
        if let SessionLiveness::Free(owner) = SessionOwner::probe(&dirs)? {
            found.push((context_id, dirs, owner));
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
    F: Fn(&str) -> std::io::Result<bool>,
{
    let found = abandoned(config).await?;
    for (context_id, dirs, _owner) in &found {
        remove_leaves(context_id, &leftover);
        match credentials.revoke_purpose(&role_purpose(context_id)).await {
            Ok(revoked) => {
                tracing::info!(%context_id, revoked, "an abandoned remote role's credentials were revoked");
            },
            Err(error) => {
                tracing::warn!(%context_id, %error, "an abandoned remote role's credentials were not revoked");
                continue;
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
            continue;
        }
        if ended && let Err(error) = tokio::fs::remove_file(dirs.ended_marker()).await {
            tracing::debug!(%context_id, %error, "a swept session's end marker was not removed");
        }
    }
    Ok(found.len())
}
