//! Creating a session's linked working copy.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use systemprompt_identifiers::engine::SessionId;

use super::branch::BranchName;
use super::error::{IsolationError, NotARepository};
use super::git;
use super::reach::Reach;
use crate::environment::{ExecutionEnvironment, FileKind};

/// What a session's working copy is made from.
#[derive(Debug, Clone)]
pub struct WorktreeRequest {
    pub session: SessionId,
    pub repository: PathBuf,
    pub root: PathBuf,
    pub base: Option<String>,
    pub branch: Option<BranchName>,
}

/// The ref a copy was branched from: the name as given or resolved, and the
/// commit it pointed at then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseRef {
    pub name: String,
    pub commit: String,
}

/// One session's linked working copy on its own branch. The isolation, base
/// and branch are what the session record keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsolatedCopy {
    pub session: SessionId,
    pub repository: PathBuf,
    pub path: PathBuf,
    pub branch: BranchName,
    pub base: BaseRef,
}

impl IsolatedCopy {
    pub async fn create(
        environment: &dyn ExecutionEnvironment,
        request: WorktreeRequest,
    ) -> Result<Self, IsolationError> {
        let repository = repository_root(environment, &request.repository).await?;
        let branch = match request.branch {
            Some(branch) => branch,
            None => BranchName::for_session(&request.session)?,
        };
        let base = resolve_base(environment, &repository, request.base.as_deref()).await?;
        environment.create_dir_all(&request.root).await?;
        let path = request.root.join(request.session.as_str());
        // Why: the working copy is made empty first, so the confined git that
        // checks it out is granted that one directory and nothing beside it.
        environment.create_dir_all(&path).await?;
        let reach = Reach::writing(&repository, &path)?;
        let mut args = git::args(&["worktree", "add", "-b", branch.as_str()]);
        args.push(path.clone().into_os_string());
        args.push(OsString::from(&base.commit));
        git::run(environment, &repository, &reach, &args).await?;
        Ok(Self {
            session: request.session,
            repository,
            path,
            branch,
            base,
        })
    }
}

pub(super) async fn repository_root(
    environment: &dyn ExecutionEnvironment,
    dir: &Path,
) -> Result<PathBuf, IsolationError> {
    let refuse = |reason| IsolationError::NotARepository {
        path: dir.to_path_buf(),
        reason,
    };
    match environment.metadata(dir).await {
        Err(_) => return Err(refuse(NotARepository::Missing)),
        Ok(meta) if meta.kind != FileKind::Dir => {
            return Err(refuse(NotARepository::NotADirectory));
        },
        Ok(_) => {},
    }
    let reach = match Reach::reading(dir) {
        Ok(reach) => reach,
        Err(IsolationError::NotARepository { reason, .. }) => return Err(refuse(reason)),
        Err(error) => return Err(error),
    };
    let out = git::output(
        environment,
        dir,
        &reach,
        &git::args(&["rev-parse", "--show-toplevel"]),
    )
    .await?;
    if !out.success {
        return Err(refuse(NotARepository::NoRepository { detail: out.stderr }));
    }
    Ok(PathBuf::from(out.stdout.trim()))
}

// Why: The repository's common git directory, the one every linked working
// copy of it shares, so two openings of one repository are one key.
pub async fn common_dir(
    environment: &dyn ExecutionEnvironment,
    dir: &Path,
) -> Result<PathBuf, IsolationError> {
    let reach = Reach::reading(dir)?;
    let out = git::run(
        environment,
        dir,
        &reach,
        &git::args(&["rev-parse", "--path-format=absolute", "--git-common-dir"]),
    )
    .await?;
    Ok(PathBuf::from(out))
}

async fn resolve_base(
    environment: &dyn ExecutionEnvironment,
    repository: &Path,
    base: Option<&str>,
) -> Result<BaseRef, IsolationError> {
    let reach = Reach::reading(repository)?;
    let name = match base {
        Some(name) => git::plain_ref(name)?.to_owned(),
        None => {
            git::run(
                environment,
                repository,
                &reach,
                &git::args(&["rev-parse", "--abbrev-ref", "HEAD"]),
            )
            .await?
        },
    };
    let spec = format!("{}^{{commit}}", git::plain_ref(&name)?);
    let commit = git::run(
        environment,
        repository,
        &reach,
        &git::args(&["rev-parse", "--verify", &spec]),
    )
    .await?;
    let name = if name == "HEAD" { commit.clone() } else { name };
    Ok(BaseRef { name, commit })
}
