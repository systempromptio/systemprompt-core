//! Running git through the execution environment, hardened against the
//! repository it runs over.
//!
//! A session may write the repository's `.git` (its hooks, its config), so
//! nothing there may choose what git runs: every invocation disables hooks,
//! the file-system monitor and attribute files, refuses every transport, and
//! reads neither the system nor the global configuration. The list mirrors
//! the one the remote workspace uses, without its HTTPS allowance (nothing
//! here fetches) and without `core.symlinks=false` (a session's working copy
//! checks out symlinks as the repository has them).
//!
//! The repository's own configuration is read first, without includes, and
//! either neutralised on the command line or the call is refused
//! (`config.rs`). Every host-side git call of a working copy goes through
//! [`output`] or [`run`]; nothing else here starts git.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::Path;

use super::config;
use super::error::IsolationError;
use crate::environment::{ExecutionEnvironment, ProcessSpec};

const NO_CONFIG: &str = "/dev/null";

pub(super) const HARDENED: [&str; 14] = [
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "protocol.allow=never",
    "-c",
    "submodule.recurse=false",
    "-c",
    "log.showSignature=false",
    "-c",
    "commit.gpgSign=false",
];

const ENVIRONMENT: [(&str, &str); 3] = [
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_CONFIG_NOSYSTEM", "1"),
    ("GIT_CONFIG_GLOBAL", NO_CONFIG),
];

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
    let mut hardened: Vec<OsString> = HARDENED.iter().map(OsString::from).collect();
    hardened.extend(config::neutralised(environment, cwd).await?);
    hardened.extend(args.iter().cloned());
    invoke(environment, cwd, hardened).await
}

pub(super) async fn invoke(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
    hardened: Vec<OsString>,
) -> Result<GitOutput, IsolationError> {
    let spec = ProcessSpec {
        program: OsString::from("git"),
        args: hardened,
        cwd: cwd.to_path_buf(),
        env: ENVIRONMENT
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect(),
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

// Why: A ref name a caller gave, refused when git could read it as an option or
// it carries whitespace or control characters.
pub(super) fn plain_ref(name: &str) -> Result<&str, IsolationError> {
    let refuse = |reason: &'static str| IsolationError::InvalidBase {
        name: name.to_owned(),
        reason,
    };
    if name.is_empty() {
        return Err(refuse("it is empty"));
    }
    if name.starts_with('-') {
        return Err(refuse(
            "it starts with '-', so git would read it as an option",
        ));
    }
    if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(refuse("it contains whitespace or a control character"));
    }
    Ok(name)
}
