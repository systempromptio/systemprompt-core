//! Running a member's [`RunHooks`](crate::contract::RunHooks) isolated from the
//! run.
//!
//! Each hook runs on its own task under its origin's timeout, so a panic is a
//! join error and a stalled hook is aborted; either is a [`HookFailure`],
//! never a crash of the claim loop. A workspace `before_run` returns is
//! accepted only when it resolves strictly under the run directory.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use systemprompt_traits::OwnedTask;

use crate::contract::{AfterRun, BeforeRun, RunHookError, SharedRunHooks};
use crate::outcome::ErrorClass;

#[derive(Debug, thiserror::Error)]
pub enum HookFailure {
    #[error("{hook} hook failed: {source}")]
    Failed {
        hook: &'static str,
        #[source]
        source: RunHookError,
    },
    #[error("{hook} hook panicked: {message}")]
    Panicked { hook: &'static str, message: String },
    #[error("{hook} hook did not finish within {timeout:?}")]
    TimedOut {
        hook: &'static str,
        timeout: Duration,
    },
    #[error("before_run returned workspace {path}, which is not under the run directory {root}", path = path.display(), root = root.display())]
    WorkspaceOutside { path: PathBuf, root: PathBuf },
}

impl HookFailure {
    #[must_use]
    pub const fn error_class(&self) -> ErrorClass {
        match self {
            Self::Failed { .. } => ErrorClass::HookDenied,
            Self::TimedOut { .. } => ErrorClass::Timeout,
            Self::Panicked { .. } | Self::WorkspaceOutside { .. } => ErrorClass::HostCrashed,
        }
    }
}

async fn isolated<T, F>(hook: &'static str, timeout: Duration, work: F) -> Result<T, HookFailure>
where
    T: Send + 'static,
    F: Future<Output = Result<T, RunHookError>> + Send + 'static,
{
    let task = OwnedTask::spawn(hook, work);
    match tokio::time::timeout(timeout, task.join()).await {
        Err(_) => Err(HookFailure::TimedOut { hook, timeout }),
        Ok(Err(join)) => Err(HookFailure::Panicked {
            hook,
            message: join.to_string(),
        }),
        Ok(Ok(Err(source))) => Err(HookFailure::Failed { hook, source }),
        Ok(Ok(Ok(value))) => Ok(value),
    }
}

pub async fn before_run(
    hooks: &SharedRunHooks,
    run: BeforeRun,
    timeout: Duration,
) -> Result<Option<PathBuf>, HookFailure> {
    let hooks = SharedRunHooks::clone(hooks);
    let root = run.layout.root.clone();
    let workspace = isolated("before_run", timeout, async move {
        hooks.before_run(&run).await
    })
    .await?;
    match workspace {
        None => Ok(None),
        Some(path) => under_root(&path, &root).await.map(Some),
    }
}

pub async fn after_run(
    hooks: &SharedRunHooks,
    run: AfterRun,
    timeout: Duration,
) -> Result<(), HookFailure> {
    let hooks = SharedRunHooks::clone(hooks);
    isolated(
        "after_run",
        timeout,
        async move { hooks.after_run(&run).await },
    )
    .await
}

async fn under_root(path: &Path, root: &Path) -> Result<PathBuf, HookFailure> {
    let outside = || HookFailure::WorkspaceOutside {
        path: path.to_path_buf(),
        root: root.to_path_buf(),
    };
    let candidate = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let (Ok(resolved), Ok(root)) = (
        tokio::fs::canonicalize(&candidate).await,
        tokio::fs::canonicalize(root).await,
    ) else {
        return Err(outside());
    };
    if resolved != root && resolved.starts_with(&root) {
        Ok(resolved)
    } else {
        Err(outside())
    }
}
