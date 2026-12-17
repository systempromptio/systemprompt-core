//! Build the `Command` used to spawn a detached agent subprocess and rotate its
//! log file.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::services::shared::Result;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use systemprompt_identifiers::{AgentName, ServiceName};
use systemprompt_loader::subprocess::ChildKind;
use systemprompt_manifest::Config;
use systemprompt_models::CliPaths;

use crate::services::agent_orchestration::{OrchestrationError, OrchestrationResult};

const MAX_LOG_SIZE: u64 = 10 * 1024 * 1024;

pub fn rotate_log_if_needed(log_path: &Path) -> Result<()> {
    if let Ok(metadata) = fs::metadata(log_path)
        && metadata.len() > MAX_LOG_SIZE
    {
        let backup_path = log_path.with_extension("log.old");
        fs::rename(log_path, &backup_path)?;
    }
    Ok(())
}

pub fn prepare_agent_log_file(agent_name: &AgentName, log_dir: &Path) -> OrchestrationResult<File> {
    if let Err(e) = fs::create_dir_all(log_dir) {
        tracing::error!(
            error = %e,
            path = %log_dir.display(),
            "Failed to create agent log directory - agent may fail to start"
        );
    }

    let log_file_path = log_dir.join(format!("agent-{}.log", agent_name));
    if let Err(e) = rotate_log_if_needed(&log_file_path) {
        tracing::warn!(
            error = %e,
            path = %log_file_path.display(),
            "Failed to rotate agent log file"
        );
    }

    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_file_path)
        .map_err(|e| {
            OrchestrationError::spawn(
                format!("Failed to create log file {}", log_file_path.display()),
                e,
            )
        })
}

#[derive(Debug)]
pub struct BuildAgentCommandParams<'a> {
    pub binary_path: &'a PathBuf,
    pub agent_name: &'a AgentName,
    pub port: u16,
    pub profile_path: &'a str,
    pub profile_variables: &'a [String],
    pub secrets_env: &'a [(String, String)],
    pub config: &'a Config,
    pub log_file: File,
}

pub struct AgentEnvironmentParams<'a> {
    pub port: u16,
    pub profile_path: &'a str,
    pub profile_variables: &'a [String],
    pub database_type: &'a str,
    pub secrets_env: &'a [(String, String)],
}

impl std::fmt::Debug for AgentEnvironmentParams<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgentEnvironmentParams")
            .field("port", &self.port)
            .field("profile_path", &self.profile_path)
            .field("database_type", &self.database_type)
            .finish_non_exhaustive()
    }
}

pub fn build_agent_environment(
    params: &AgentEnvironmentParams<'_>,
    lookup: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    let AgentEnvironmentParams {
        port,
        profile_path,
        profile_variables,
        database_type,
        secrets_env,
    } = *params;
    let mut env = systemprompt_models::subprocess::inherited_parent_env(lookup, profile_variables);

    env.push(("SYSTEMPROMPT_PROFILE".to_owned(), profile_path.to_owned()));
    env.push(("AGENT_PORT".to_owned(), port.to_string()));
    env.push(("DATABASE_TYPE".to_owned(), database_type.to_owned()));
    env.extend(secrets_env.iter().cloned());

    env
}

pub fn build_agent_command(params: BuildAgentCommandParams<'_>) -> Command {
    let BuildAgentCommandParams {
        binary_path,
        agent_name,
        port,
        profile_path,
        profile_variables,
        secrets_env,
        config,
        log_file,
    } = params;
    let mut command = Command::new(binary_path);
    for arg in CliPaths::agent_run_args() {
        command.arg(arg);
    }
    command
        .arg("--agent-name")
        .arg(agent_name.as_str())
        .arg("--port")
        .arg(port.to_string())
        .env_clear();

    let environment = AgentEnvironmentParams {
        port,
        profile_path,
        profile_variables,
        database_type: &config.database_type,
        secrets_env,
    };
    for (key, value) in build_agent_environment(&environment, |name| std::env::var(name).ok()) {
        command.env(key, value);
    }

    command
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::from(log_file))
        .stdin(std::process::Stdio::null());

    systemprompt_loader::subprocess::mark_child(
        &mut command,
        ChildKind::Agent,
        &ServiceName::of_agent(agent_name),
    );
    systemprompt_loader::subprocess::place_in_own_process_group(&mut command);

    command
}
