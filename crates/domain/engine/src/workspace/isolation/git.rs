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
//! On the host, every git process runs confined to the git binaries
//! themselves (`binaries.rs`): it may execute only the settled git
//! executable, its exec path and its loader, nothing under the repository,
//! the workspace, HOME or any other root a session can write; it has no
//! network; and it writes only what its [`Reach`] names (the repository's
//! own `.git` and the working copy being made or removed). So a filter
//! driver, hook, include or helper that a session swaps into the
//! repository's configuration while a call runs fails to start: the check
//! below is no longer what keeps it from running. Where this system cannot
//! confine git, host-side git over a repository the writer registry records
//! a confined writer for is refused ([`IsolationError::Unconfinable`]), and
//! any other runs unconfined with the overrides alone, with a warning.
//!
//! As defence in depth the repository's own configuration is still read
//! first, without includes, and either neutralised on the command line or
//! the call is refused (`config.rs`). Every host-side git call of a working
//! copy goes through [`output`] or [`run`]; nothing else here starts git
//! over a repository ([`exec_path`] asks the settled executable where its
//! helpers are, outside any repository).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tokio::process::Child;

use super::error::{GitUnsettled, IsolationError};
use super::reach::Reach;
use super::registry::WriterRegistry;
use super::{binaries, config};
use crate::environment::{
    ExecutionEnvironment, ExecutionMode, HostEnvironment, ProcessSpec, sandbox,
};

const NO_CONFIG: &str = "/dev/null";
const ROOT: &str = "/";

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
    reach: &Reach,
    args: &[OsString],
) -> Result<GitOutput, IsolationError> {
    let mut hardened: Vec<OsString> = HARDENED.iter().map(OsString::from).collect();
    hardened.extend(config::neutralised(environment, reach).await?);
    hardened.extend(args.iter().cloned());
    invoke(environment, cwd, reach, hardened).await
}

// Why: Runs git over `repository` exactly as every host-side call does, but
// without the configuration check, so a test can prove the confinement alone
// keeps a program the repository chose from running. With `copy` the call
// may write the repository's `.git` and that working copy. Returns whether
// git succeeded and its standard error.
#[doc(hidden)]
pub async fn without_the_configuration_check(
    repository: &Path,
    copy: Option<&Path>,
    cwd: &Path,
    args: &[&str],
) -> Result<(bool, String), IsolationError> {
    let reach = match copy {
        Some(copy) => Reach::writing(repository, copy)?,
        None => Reach::reading(repository)?,
    };
    let mut hardened: Vec<OsString> = HARDENED.iter().map(OsString::from).collect();
    hardened.extend(args.iter().map(OsString::from));
    let out = invoke(&HostEnvironment::new(), cwd, &reach, hardened).await?;
    Ok((out.success, out.stderr))
}

// Why: Runs git from the root directory with no repository above it, for a
// call that names its files itself.
pub(super) async fn invoke_outside(
    environment: &dyn ExecutionEnvironment,
    reach: &Reach,
    hardened: Vec<OsString>,
) -> Result<GitOutput, IsolationError> {
    let root = Path::new(ROOT);
    let ceiling = (
        OsString::from("GIT_CEILING_DIRECTORIES"),
        OsString::from(ROOT),
    );
    spawned(environment, root, reach, hardened, Some(ceiling)).await
}

pub(super) async fn invoke(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
    reach: &Reach,
    hardened: Vec<OsString>,
) -> Result<GitOutput, IsolationError> {
    spawned(environment, cwd, reach, hardened, None).await
}

async fn spawned(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
    reach: &Reach,
    hardened: Vec<OsString>,
    extra: Option<(OsString, OsString)>,
) -> Result<GitOutput, IsolationError> {
    let spec = ProcessSpec {
        program: OsString::from("git"),
        args: hardened,
        cwd: cwd.to_path_buf(),
        env: ENVIRONMENT
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .chain(extra)
            .collect(),
    };
    let mut child = if environment.mode() == ExecutionMode::Unrestricted {
        on_the_host(spec, reach).await?
    } else {
        environment.spawn(&spec)?
    };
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

// Why: Starts host-side git confined to its own binaries, or refuses where
// this system cannot confine it and a confined session has written the
// repository.
async fn on_the_host(mut spec: ProcessSpec, reach: &Reach) -> Result<Child, IsolationError> {
    if !sandbox::tool_confinement_available() {
        let marked = WriterRegistry::user().map_or_else(
            |_unreadable| Some(reach.repository.clone()),
            |registry| marked_by(&registry, reach),
        );
        if let Some(root) = marked {
            return Err(IsolationError::Unconfinable {
                path: root,
                reason: "a confined session has written it (or the writer registry cannot tell), \
                         and this system cannot confine git",
            });
        }
        tracing::warn!(
            repository = %reach.repository.display(),
            "host-side git runs unconfined: this system cannot confine it"
        );
        return Ok(HostEnvironment::new().spawn(&spec)?);
    }
    let binaries = binaries::settled().await?;
    spec.program = binaries.git.clone().into_os_string();
    for name in ["GIT_EXEC_PATH", "PATH"] {
        spec.env.push((
            OsString::from(name),
            binaries.exec_path.clone().into_os_string(),
        ));
    }
    let confinement = reach.confinement(binaries.executable());
    Ok(sandbox::launch_tool(&confinement, &spec)?)
}

// Why: The marked root a call within `reach` would touch: its working tree's
// or its common git directory's, which may lie inside a marked root even when
// the working tree does not.
fn marked_by(registry: &WriterRegistry, reach: &Reach) -> Option<PathBuf> {
    registry
        .marked(&reach.repository)
        .or_else(|| reach.common().and_then(|common| registry.marked(common)))
}

// Why: Whether host-side git reading `dir` would touch a root a confined
// session has written, as the check where git cannot be confined decides it,
// for the test crate.
#[doc(hidden)]
pub fn written_by_a_confined_session(
    registry: &WriterRegistry,
    dir: &Path,
) -> Result<Option<PathBuf>, IsolationError> {
    Ok(marked_by(registry, &Reach::reading(dir)?))
}

// Why: Where the settled git executable keeps its helpers. Run from the
// root directory, outside any repository, with git's own variables only.
pub(super) async fn exec_path(git: &Path) -> Result<PathBuf, GitUnsettled> {
    let spec = ProcessSpec {
        program: git.as_os_str().to_owned(),
        args: vec![OsString::from("--exec-path")],
        cwd: PathBuf::from(ROOT),
        env: ENVIRONMENT
            .iter()
            .map(|(name, value)| (OsString::from(name), OsString::from(value)))
            .collect(),
    };
    let mut child = HostEnvironment::new()
        .spawn(&spec)
        .map_err(GitUnsettled::ExecPath)?;
    drop(child.stdin.take());
    let out = child.wait_with_output().await.map_err(GitUnsettled::Wait)?;
    if !out.status.success() {
        return Err(GitUnsettled::ExecPathFailed {
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        });
    }
    Ok(PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
}

pub(super) async fn run(
    environment: &dyn ExecutionEnvironment,
    cwd: &Path,
    reach: &Reach,
    args: &[OsString],
) -> Result<String, IsolationError> {
    let out = output(environment, cwd, reach, args).await?;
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
