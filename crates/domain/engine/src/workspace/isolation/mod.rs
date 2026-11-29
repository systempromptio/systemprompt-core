//! Isolated working copies: a session may run in its own linked working
//! copy of a repository, on its own branch, so two writing sessions on one
//! repository do not collide.
//!
//! - [`WorkspaceIsolation`]: whether a session shares the directory it was
//!   opened on or works in its own copy.
//! - [`required_isolation`]: the rule that decides it, given the live writing
//!   sessions of the repository.
//! - [`IsolatedCopy`]: one linked working copy, created on a new branch from a
//!   base and removed only when its branch holds nothing that exists nowhere
//!   else, or on explicit confirmation.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod branch;
mod cleanup;
mod config;
mod copy;
mod error;
mod git;
mod required;

pub use branch::BranchName;
pub use cleanup::{Cleanup, HeldWork};
pub use copy::{BaseRef, IsolatedCopy, WorktreeRequest, common_dir};
pub use error::{IsolationError, IsolationRefused, NotARepository};
pub use required::{WorkspaceIsolation, required_isolation};
