//! Why a working copy was not created, removed or allowed.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use systemprompt_identifiers::engine::SessionId;

use super::cleanup::HeldWork;
use crate::environment::EnvironmentError;

/// Why a directory cannot hold a linked working copy.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotARepository {
    #[error("it does not exist")]
    Missing,
    #[error("it is not a directory")]
    NotADirectory,
    #[error("git does not find a repository there: {detail}")]
    NoRepository { detail: String },
}

/// The failure of creating, inspecting or removing a working copy.
#[derive(Debug, thiserror::Error)]
pub enum IsolationError {
    #[error("{path} is not a git repository: {reason}")]
    NotARepository {
        path: PathBuf,
        reason: NotARepository,
    },
    #[error("invalid branch name {name:?}: {reason}")]
    InvalidBranch { name: String, reason: &'static str },
    #[error("invalid base {name:?}: {reason}")]
    InvalidBase { name: String, reason: &'static str },
    #[error("git {args} exited with {code:?}: {stderr}")]
    Git {
        args: String,
        code: Option<i32>,
        stderr: String,
    },
    #[error("the repository's configuration key {key:?} is refused: {reason}")]
    UnsafeConfig { key: String, reason: &'static str },
    #[error("could not start git: {0}")]
    Environment(#[from] EnvironmentError),
    #[error("could not wait for git: {0}")]
    Wait(#[source] std::io::Error),
    #[error("the working copy at {path} was kept: {held}")]
    CleanupRefused { path: PathBuf, held: HeldWork },
}

/// Why the isolation a session asked for cannot be given.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IsolationRefused {
    #[error("a working copy needs a git repository")]
    WorktreeUnavailable,
    #[error(
        "session {active} already writes here and this is not a git repository, so a second \
         writing session can neither share it nor have its own working copy"
    )]
    SecondWriterOutsideRepository { active: SessionId },
    #[error(
        "session {active} already writes in this repository; a second writing session gets \
             its own working copy"
    )]
    SharedWhileWriting { active: SessionId },
}
