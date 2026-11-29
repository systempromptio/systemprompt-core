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
//! A repository's own configuration may also name filter drivers, which git
//! runs on checkout (`smudge`, `process`) and on status (`clean`) for every
//! path its attributes assign them, from `.gitattributes` in the tree and
//! `.git/info/attributes`. Before every invocation the configured driver
//! names are read (`git config --name-only --get-regexp '^filter\.'`, which
//! follows includes) and each is overridden on the command line with empty
//! commands and `required=false`, so git applies no filter at all. A driver
//! name that cannot be written as a command-line override refuses the call.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::Path;

use super::error::IsolationError;
use crate::environment::{ExecutionEnvironment, ProcessSpec};

const NO_CONFIG: &str = "/dev/null";

const HARDENED: [&str; 8] = [
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "protocol.allow=never",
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

const FILTER_KEYS: [&str; 4] = ["smudge=", "clean=", "process=", "required=false"];

pub(super) async fn output(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
    args: &[OsString],
) -> Result<GitOutput, IsolationError> {
    let mut hardened: Vec<OsString> = HARDENED.iter().map(OsString::from).collect();
    for name in filter_drivers(environment, cwd).await? {
        for key in FILTER_KEYS {
            hardened.push(OsString::from("-c"));
            hardened.push(OsString::from(format!("filter.{name}.{key}")));
        }
    }
    hardened.extend(args.iter().cloned());
    invoke(environment, cwd, hardened).await
}

// Why: The filter driver names the repository's configuration defines. git
// exits 1 when there are none; any other failure refuses the call, since the
// command it guards would read the same configuration.
async fn filter_drivers(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
) -> Result<Vec<String>, IsolationError> {
    let mut query: Vec<OsString> = HARDENED.iter().map(OsString::from).collect();
    query.extend(args(&[
        "config",
        "--name-only",
        "--get-regexp",
        "^filter\\.",
    ]));
    let out = invoke(environment, cwd, query).await?;
    if !out.success {
        if out.code == Some(1) || out.stderr.contains("not a git repository") {
            return Ok(Vec::new());
        }
        return Err(IsolationError::Git {
            args: "config --get-regexp ^filter\\.".to_owned(),
            code: out.code,
            stderr: out.stderr,
        });
    }
    let mut names = Vec::new();
    for key in out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        let name = key
            .strip_prefix("filter.")
            .and_then(|rest| rest.rsplit_once('.'))
            .map(|(name, _)| name)
            .filter(|name| {
                !name.is_empty() && !name.contains('=') && !name.chars().any(char::is_control)
            });
        let Some(name) = name else {
            return Err(IsolationError::Git {
                args: "config --get-regexp ^filter\\.".to_owned(),
                code: out.code,
                stderr: format!("a filter driver named in {key:?} cannot be overridden"),
            });
        };
        if !names.iter().any(|known| known == name) {
            names.push(name.to_owned());
        }
    }
    Ok(names)
}

async fn invoke(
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
