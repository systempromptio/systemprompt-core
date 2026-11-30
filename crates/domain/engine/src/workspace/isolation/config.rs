//! What a repository's own configuration may and may not name before the
//! engine runs git over it on the host.
//!
//! git evaluates `include.path` and `includeIf "gitdir:…"` / `"onbranch:…"`
//! against the repository context of each process it starts, and a checkout
//! runs in a child whose git directory and branch differ from the caller's.
//! So no list of driver names read in one context can be trusted for
//! another. Instead the repository's configuration file (the common git
//! directory's `config`) is read whole, without following includes and
//! outside any repository (`git config --no-includes --file`, so git's own
//! set-up never reads an include either), and:
//!
//! - any `include.*` or `includeIf.*` key refuses the call, as does
//!   `extensions.worktreeConfig` (a per-working-copy file the scan cannot see
//!   in advance) and `core.worktree`;
//! - every filter driver it names is overridden on the command line with empty
//!   commands and `required=false`, so no smudge, clean or process command
//!   runs;
//! - any key whose value git would run as a program refuses the call, at any
//!   depth (`gpg.program` as well as `gpg.ssh.program`): a variable named or
//!   ending `program`, `command`, `cmd`, `editor` or `hook`, a `helper`,
//!   `pager`, `askpass`, `gitproxy`, `textconv`, `driver`, `external`,
//!   `receivepack` or `uploadpack`, a browser's or man viewer's `path`, any
//!   `pager.*`, and any `trace2.*` target. So `core.sshCommand`, `core.pager`,
//!   `core.editor`, `sequence.editor` and `credential.helper` are refused, as
//!   are diff and merge drivers. Aliases are not: no call here names one.
//!
//! This check is defence in depth. git rereads the file in the process the
//! check guards, so a concurrent writer could change it in between; what
//! keeps a changed configuration from running anything is the confinement
//! every host-side git runs under (`git.rs`).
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

use super::error::IsolationError;
use super::git::{GitOutput, HARDENED, invoke_outside};
use super::reach::Reach;
use crate::environment::ExecutionEnvironment;

const REFUSED_PREFIXES: [&str; 3] = ["include.", "includeif.", "trace2."];
const REFUSED_KEYS: [&str; 3] = [
    "extensions.worktreeconfig",
    "core.worktree",
    "diff.external",
];
const EXECUTED: [&str; 9] = [
    "helper",
    "pager",
    "askpass",
    "gitproxy",
    "textconv",
    "driver",
    "external",
    "receivepack",
    "uploadpack",
];
const EXECUTED_SUFFIXES: [&str; 5] = ["program", "command", "cmd", "editor", "hook"];
const FILTER_KEYS: [&str; 4] = ["smudge=", "clean=", "process=", "required=false"];

// Why: The command-line overrides that neutralise the repository's own
// configuration for one git call within `reach`, or the key that refuses it.
pub(super) async fn neutralised(
    environment: &dyn ExecutionEnvironment,
    reach: &Reach,
) -> Result<Vec<OsString>, IsolationError> {
    let Some(file) = reach.config.as_deref().filter(|file| file.exists()) else {
        return Ok(Vec::new());
    };
    let mut query: Vec<OsString> = HARDENED.iter().map(OsString::from).collect();
    query
        .extend(["config", "--no-includes", "--name-only", "--list", "--file"].map(OsString::from));
    query.push(file.as_os_str().to_owned());
    let out = invoke_outside(environment, reach, query).await?;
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
            args: "config --no-includes --list --file".to_owned(),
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
    let (name, variable) = match rest.rsplit_once('.') {
        Some((name, variable)) => (Some(name), variable),
        None => (None, rest),
    };
    match (section, name) {
        ("filter", Some(name)) => {
            if name.is_empty() || name.contains('=') || name.chars().any(char::is_control) {
                return Err(refuse("the filter driver cannot be overridden"));
            }
            Ok(Some(name.to_owned()))
        },
        ("filter" | "alias", _) => Ok(None),
        ("pager", _) => Err(refuse("a pager runs a program the repository chose")),
        ("browser" | "man", Some(_)) if variable == "path" => {
            Err(refuse("a viewer path runs a program the repository chose"))
        },
        _ if executes(variable) => Err(refuse(
            "its value is a program the repository chose, which git would run",
        )),
        _ => Ok(None),
    }
}

fn executes(variable: &str) -> bool {
    EXECUTED.contains(&variable) || EXECUTED_SUFFIXES.iter().any(|end| variable.ends_with(end))
}
