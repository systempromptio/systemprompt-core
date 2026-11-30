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
//! - [`WriterRegistry`]: the per-user registry every writer on this computer,
//!   confined or not, takes a slot in, keyed by the identity of the root it
//!   writes, and which records the roots a confined writer has written.
//!
//! Every host-side git process runs confined to the git binaries (`git.rs`),
//! so nothing a repository names in its configuration runs on the host.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod binaries;
mod branch;
mod cleanup;
mod config;
mod copy;
mod error;
mod git;
mod platform;
mod reach;
mod registry;
mod required;

#[doc(hidden)]
pub use binaries::settling_git_at;
pub use branch::BranchName;
pub use cleanup::{Cleanup, HeldWork};
pub use copy::{BaseRef, IsolatedCopy, WorktreeRequest, common_dir};
pub use error::{GitUnsettled, IsolationError, IsolationRefused, NotARepository};
#[doc(hidden)]
pub use git::{without_the_configuration_check, written_by_a_confined_session};
pub use registry::{RegistryError, RegistrySlot, WriterRegistry};
pub use required::{WorkspaceIsolation, required_isolation};
