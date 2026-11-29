//! What a `Remote` role leaves behind when the server stops before the
//! role is finished, and the start-up sweep that withdraws it.
//!
//! A role's PAT is bound to its session's own purpose,
//! [`role_purpose`] (`remote-session:<context id>`), and its data root
//! exists only while it runs: the pump removes it when the role ends. A
//! session directory under this node's sessions root that still holds a data
//! root therefore names a role that was running when the server stopped,
//! provided the data root was last changed before this process composed its
//! `Remote` launcher (`booted`): no start can reach the launcher before then,
//! so a session started while the sweep runs is never taken for abandoned.
//! The sweep first kills and removes the session's leftover cgroup leaf
//! (`role_cgroup_leaf`) through the caller's `leftover`, then revokes every
//! key issued for that session's purpose (and ends the gateway session bound
//! to it), records the session `Failed`, and removes the data root. The sessions root is the node's own, so the sweep never
//! touches a session another node is running.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::SystemTime;

use systemprompt_identifiers::ContextId;
use systemprompt_models::sessions::SessionState;

use super::config::RemoteRuntimeConfig;
use super::workspace::SessionDirs;
use crate::credentials::RunCredentialService;
use crate::sessions::SessionService;

pub const ROLE_PURPOSE_PREFIX: &str = "remote-session:";

#[must_use]
pub fn role_purpose(context_id: &ContextId) -> String {
    format!("{ROLE_PURPOSE_PREFIX}{context_id}")
}

#[must_use]
pub fn role_cgroup_leaf(context_id: &ContextId) -> String {
    format!("remote-session-{context_id}")
}

#[must_use]
pub fn is_role_purpose(purpose: &str) -> bool {
    purpose.starts_with(ROLE_PURPOSE_PREFIX)
}

async fn abandoned(
    config: &RemoteRuntimeConfig,
    booted: SystemTime,
) -> std::io::Result<Vec<(ContextId, SessionDirs)>> {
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
        let changed = match tokio::fs::metadata(&dirs.data).await {
            Ok(meta) => meta.modified()?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if changed < booted {
            found.push((context_id, dirs));
        }
    }
    Ok(found)
}

pub async fn sweep_abandoned<F>(
    config: &RemoteRuntimeConfig,
    sessions: &SessionService,
    credentials: &RunCredentialService,
    booted: SystemTime,
    leftover: F,
) -> std::io::Result<usize>
where
    F: Fn(&str) -> std::io::Result<bool>,
{
    let found = abandoned(config, booted).await?;
    for (context_id, dirs) in &found {
        match leftover(&role_cgroup_leaf(context_id)) {
            Ok(true) => {
                tracing::info!(%context_id, "an abandoned remote role's cgroup leaf was killed and removed");
            },
            Ok(false) => {},
            Err(error) => {
                tracing::warn!(%context_id, %error, "an abandoned remote role's cgroup leaf was not removed");
            },
        }
        match credentials.revoke_purpose(&role_purpose(context_id)).await {
            Ok(revoked) => {
                tracing::info!(%context_id, revoked, "an abandoned remote role's credentials were revoked");
            },
            Err(error) => {
                tracing::warn!(%context_id, %error, "an abandoned remote role's credentials were not revoked");
                continue;
            },
        }
        if let Err(error) = sessions
            .update_state(context_id, SessionState::Failed)
            .await
        {
            tracing::warn!(%context_id, %error, "an abandoned remote session was not marked failed");
        }
        if let Err(error) = tokio::fs::remove_dir_all(&dirs.data).await {
            tracing::warn!(%context_id, %error, "an abandoned remote role's data root was not removed");
        }
    }
    Ok(found.len())
}
