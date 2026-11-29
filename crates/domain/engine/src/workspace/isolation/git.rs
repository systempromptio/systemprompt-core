//! Running git through the execution environment.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::Path;

use super::error::IsolationError;
use crate::environment::{ExecutionEnvironment, ProcessSpec};

/// What a finished git command printed and how it exited.
pub(super) struct GitOutput {
    pub(super) success: bool,
    pub(super) code: Option<i32>,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

pub(super) async fn output(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
    args: &[OsString],
) -> Result<GitOutput, IsolationError> {
    let spec = ProcessSpec {
        program: OsString::from("git"),
        args: args.to_vec(),
        cwd: cwd.to_path_buf(),
        env: vec![(OsString::from("GIT_TERMINAL_PROMPT"), OsString::from("0"))],
    };
    let mut child = environment.spawn(&spec)?;
    // Why: git is never asked anything; closing its input keeps a prompt from
    // waiting forever.
    drop(child.stdin.take());
    let out = child
        .wait_with_output()
        .await
        .map_err(IsolationError::Wait)?;
    Ok(GitOutput {
        success: out.status.success(),
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
    })
}

/// Runs git and returns its trimmed output, or the failure naming the command.
pub(super) async fn run(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
    args: &[OsString],
) -> Result<String, IsolationError> {
    let out = output(environment, cwd, args).await?;
    if out.success {
        return Ok(out.stdout.trim().to_owned());
    }
    Err(IsolationError::Git {
        args: args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" "),
        code: out.code,
        stderr: out.stderr,
    })
}

pub(super) fn args(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}
