//! What a repository's own configuration may and may not name before the
//! engine runs git over it on the host.
//!
//! git evaluates `include.path` and `includeIf "gitdir:…"` / `"onbranch:…"`
//! against the repository context of each process it starts, and a checkout
//! runs in a child whose git directory and branch differ from the caller's.
//! So no list of driver names read in one context can be trusted for
//! another. Instead the repository's configuration file is read whole,
//! without following includes (`git config --local --no-includes`), and:
//!
//! - any `include.*` or `includeIf.*` key refuses the call, as does
//!   `extensions.worktreeConfig` (a per-working-copy file the scan cannot see
//!   in advance) and `core.worktree`;
//! - every filter driver it names is overridden on the command line with empty
//!   commands and `required=false`, so no smudge, clean or process command
//!   runs;
//! - a diff driver command or textconv, a merge driver, `diff.external`, a
//!   `*.program` for signature checks and any `trace2.*` target refuse the
//!   call: none can be neutralised by an override that git reads as "none".
//!
//! Hooks, the file-system monitor, the global attributes file, submodule
//! recursion and signature display are overridden for every call (`git.rs`),
//! and every transport is refused, so ssh commands, proxies, askpass and
//! credential helpers never run. Alternates only name more object
//! directories to read; they run nothing.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::Path;

use super::error::IsolationError;
use super::git::{GitOutput, HARDENED, invoke};
use crate::environment::ExecutionEnvironment;

const REFUSED_PREFIXES: [&str; 3] = ["include.", "includeif.", "trace2."];
const REFUSED_KEYS: [&str; 3] = [
    "extensions.worktreeconfig",
    "core.worktree",
    "diff.external",
];
const FILTER_KEYS: [&str; 4] = ["smudge=", "clean=", "process=", "required=false"];

// Why: The command-line overrides that neutralise the repository's own
// configuration for one git call over `cwd`, or the key that refuses it.
pub(super) async fn neutralised(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
) -> Result<Vec<OsString>, IsolationError> {
    let mut query: Vec<OsString> = HARDENED.iter().map(OsString::from).collect();
    query.extend(
        [
            "config",
            "--local",
            "--no-includes",
            "--name-only",
            "--list",
        ]
        .iter()
        .map(OsString::from),
    );
    let out = invoke(environment, cwd, query).await?;
    let mut names: Vec<String> = Vec::new();
    for key in keys(&out)? {
        if let Some(name) = driver(&key)?
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let mut overrides = Vec::new();
    for name in names {
        for setting in FILTER_KEYS {
            overrides.push(OsString::from("-c"));
            overrides.push(OsString::from(format!("filter.{name}.{setting}")));
        }
    }
    Ok(overrides)
}

fn keys(out: &GitOutput) -> Result<Vec<String>, IsolationError> {
    if !out.success {
        let outside = out.stderr.contains("not a git repository")
            || out.stderr.contains("inside a git repository");
        if outside {
            return Ok(Vec::new());
        }
        return Err(IsolationError::Git {
            args: "config --local --no-includes --list".to_owned(),
            code: out.code,
            stderr: out.stderr.clone(),
        });
    }
    Ok(out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .collect())
}

// Why: The filter driver a configuration key names, if any; refuses a key
// that no override can neutralise. git lower-cases the section and the
// variable and keeps the subsection as written.
fn driver(key: &str) -> Result<Option<String>, IsolationError> {
    let refuse = |reason: &'static str| IsolationError::UnsafeConfig {
        key: key.to_owned(),
        reason,
    };
    if REFUSED_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(prefix))
    {
        return Err(refuse(
            "git reads it differently in every process it starts",
        ));
    }
    if REFUSED_KEYS.contains(&key) {
        return Err(refuse(
            "it changes what git reads or runs beyond this check",
        ));
    }
    let Some((section, rest)) = key.split_once('.') else {
        return Ok(None);
    };
    let Some((name, variable)) = rest.rsplit_once('.') else {
        return Ok(None);
    };
    match (section, variable) {
        ("filter", _) => {
            if name.is_empty() || name.contains('=') || name.chars().any(char::is_control) {
                return Err(refuse("the filter driver cannot be overridden"));
            }
            Ok(Some(name.to_owned()))
        },
        ("diff", "command" | "textconv") | ("merge", "driver") => Err(refuse(
            "a diff or merge driver runs a program the repository chose",
        )),
        (_, "program") => Err(refuse(
            "a signature program runs a program the repository chose",
        )),
        _ => Ok(None),
    }
}
