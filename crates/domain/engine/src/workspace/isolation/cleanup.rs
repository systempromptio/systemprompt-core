//! Removing a working copy only when nothing would be lost.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use super::copy::IsolatedCopy;
use super::error::IsolationError;
use super::git;
use crate::environment::ExecutionEnvironment;

/// How a removal is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cleanup {
    /// Remove only if the copy holds nothing that exists nowhere else.
    IfNothingHeld,
    /// The user confirmed: remove the copy and its branch whatever they hold.
    Confirmed,
}

/// Work a copy holds that exists nowhere else: commits on its branch that
/// neither its base nor any remote-tracking branch contains, and paths with
/// changes not committed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeldWork {
    pub unpushed_commits: Vec<String>,
    pub uncommitted_paths: Vec<String>,
}

impl HeldWork {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.unpushed_commits.is_empty() && self.uncommitted_paths.is_empty()
    }
}

impl fmt::Display for HeldWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} commit(s) neither merged nor pushed, {} uncommitted path(s)",
            self.unpushed_commits.len(),
            self.uncommitted_paths.len()
        )
    }
}

impl IsolatedCopy {
    /// What the copy holds that exists nowhere else.
    pub async fn held_work(
        &self,
        environment: &dyn ExecutionEnvironment,
    ) -> Result<HeldWork, IsolationError> {
        let not_elsewhere = git::run(
            environment,
            &self.repository,
            &git::args(&[
                "rev-list",
                self.branch.as_str(),
                "--not",
                &self.base.name,
                "--remotes",
            ]),
        )
        .await?;
        let status = git::run(
            environment,
            &self.path,
            &git::args(&["status", "--porcelain", "--untracked-files=all"]),
        )
        .await?;
        Ok(HeldWork {
            unpushed_commits: lines(&not_elsewhere),
            uncommitted_paths: status
                .lines()
                .filter_map(|line| line.get(3..))
                .map(str::to_owned)
                .collect(),
        })
    }

    /// Removes the copy and its branch. Without confirmation, a copy that
    /// holds work is kept and the refusal says what it holds.
    pub async fn remove(
        &self,
        environment: &dyn ExecutionEnvironment,
        cleanup: Cleanup,
    ) -> Result<(), IsolationError> {
        if cleanup == Cleanup::IfNothingHeld {
            let held = self.held_work(environment).await?;
            if !held.is_empty() {
                return Err(IsolationError::CleanupRefused {
                    path: self.path.clone(),
                    held,
                });
            }
        }
        let mut args = git::args(&["worktree", "remove", "--force"]);
        args.push(self.path.clone().into_os_string());
        git::run(environment, &self.repository, &args).await?;
        git::run(
            environment,
            &self.repository,
            &git::args(&["branch", "-D", self.branch.as_str()]),
        )
        .await?;
        Ok(())
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}
