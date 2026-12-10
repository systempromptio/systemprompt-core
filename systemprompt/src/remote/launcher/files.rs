//! The files a Remote role is started with, written into the session's data
//! root before it starts: the prompt, the agent prompt a registered source
//! names, and the owner's agent override as JSON at
//! [`AGENT_OVERRIDE_FILE`], and for a re-launch the session's engine changes as
//! JSON lines at [`ENGINE_CHANGES_FILE`]. Each goes to the role as a path,
//! never as text on its command line or standard input. Each is written
//! owner-only (mode `0600` on unix).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

use systemprompt_agent_runs::remote::RoleLaunch;
use systemprompt_models::sessions::{
    AGENT_OVERRIDE_FILE, ENGINE_CHANGES_FILE, EngineChangedPayload,
};

const PROMPT_FILE: &str = "prompt.txt";
const AGENT_PROMPT_FILE: &str = "agent-prompt.txt";

#[derive(Debug)]
pub(super) struct RoleFiles {
    pub(super) prompt: PathBuf,
    pub(super) agent_prompt: Option<PathBuf>,
    pub(super) agent_override: Option<PathBuf>,
    pub(super) engine_changes: Option<PathBuf>,
}

pub(super) async fn write(launch: &RoleLaunch<'_>) -> std::io::Result<RoleFiles> {
    let prompt = launch.data_root.join(PROMPT_FILE);
    write_private(&prompt, launch.prompt.as_bytes()).await?;
    let agent_prompt = match launch.agent_prompt {
        Some(text) => {
            let path = launch.data_root.join(AGENT_PROMPT_FILE);
            write_private(&path, text.as_bytes()).await?;
            Some(path)
        },
        None => None,
    };
    let agent_override = match launch.agent_override.filter(|spec| !spec.is_empty()) {
        Some(spec) => {
            let path = launch.data_root.join(AGENT_OVERRIDE_FILE);
            let encoded = spec.encode().map_err(std::io::Error::other)?;
            write_private(&path, &encoded).await?;
            Some(path)
        },
        None => None,
    };
    let engine_changes = match launch.engine_changes {
        Some(changes) => {
            let path = launch.data_root.join(ENGINE_CHANGES_FILE);
            let encoded =
                EngineChangedPayload::encode_lines(changes).map_err(std::io::Error::other)?;
            write_private(&path, &encoded).await?;
            Some(path)
        },
        None => None,
    };
    Ok(RoleFiles {
        prompt,
        agent_prompt,
        agent_override,
        engine_changes,
    })
}
async fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(path).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).await?;
    }
    file.write_all(bytes).await?;
    file.flush().await
}
