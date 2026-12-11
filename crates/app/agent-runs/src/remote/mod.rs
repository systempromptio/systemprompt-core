//! The `Remote` runtime: this binary's headless role, started confined.
//!
//! The instance starts the role for a session at the configured isolation
//! level, over a workspace it provisions, and keeps the session's record from
//! what the role writes.
//!
//! [`RemoteRunHandler::start`] is the one way a `Remote` session begins. It
//! refuses, with a typed [`RemoteStartError`], a mode the instance does not
//! allow, an isolation level this node cannot start (never substituting a
//! weaker one), an owner already at the per-user cap and a node at its
//! per-node cap. It then records the session, which takes its place under the
//! per-user cap before anything is fetched, provisions the workspace (none,
//! or a repository checkout; a failed checkout records the session `Failed`,
//! which gives the place back), records the prompt, starts the role through
//! the [`RoleLauncher`] and hands the role's output to one pump task owned by
//! the instance's [`BackgroundTasks`](systemprompt_traits::BackgroundTasks).
//!
//! The pump appends each AG-UI event the role writes to the session log,
//! opens a governance approval for each call the role holds (which writes
//! the owner's notification in the same transaction), and passes the
//! recorded decision, steering and cancel back to the role through
//! [`RemoteSessions`], the node's [`SessionRuntime`](crate::SessionRuntime).
//! When the role ends, the session's state is its outcome, a checkout's
//! changes are left as a patch beside the workspace, and the role's
//! credentials are revoked.
//!
//! Every provisional value (isolation level, caps, wall clock, approval
//! timeout) is one field of [`RemoteRuntimeConfig`].
//!
//! This crate holds no sandbox: the [`RoleLauncher`] that starts the role
//! confined is provided to the resolver by the composition (as a
//! [`DynRoleLauncher`]), since the sandbox backend is another capability's.
//! A node provided none reports `Remote` unavailable and refuses every start.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod availability;
mod choice;
mod clock;
mod config;
mod error;
mod grants;
mod handler;
mod launcher;
mod owner;
mod pump;
mod reaper;
mod runtime;
mod sweep;
mod targets;
mod workspace;

pub use availability::mode_report;
pub use choice::{
    ChoiceRefused, DEFAULT_AGENT, MAX_CHOICE_LEN, PLAN_AGENT, chosen_agent, vet_effort, vet_model,
};
pub use clock::RoleClock;
pub use config::{CheckoutLimits, OWED_BEFORE_DEFAULT, RemoteRuntimeConfig, RoleLimits};
pub use error::{RemoteRunError, RemoteStartError, RoleNotRevoked};
pub use grants::SessionGrants;
pub use handler::{Relaunch, RemoteRunHandler, RemoteRunParts, StartOrigin};
pub use launcher::{
    AgentOverrideSource, AgentPromptSource, DynAgentOverrideSource, DynAgentPromptSource,
    DynRoleLauncher, RoleEnd, RoleGuard, RoleLaunch, RoleLauncher, RoleProcess,
};
pub use owner::{SessionLiveness, SessionOwner};
pub use reaper::RemoteReleasedReaperJob;
pub use runtime::RemoteSessions;
pub use sweep::{checkout_cgroup_leaf, role_cgroup_leaf, sweep_abandoned};
pub use targets::HeldTargets;
pub use workspace::{
    CheckoutLeaf, SessionDirs, VettedRepository, leave_changes, resolve_pin_supported, run_bounded,
    run_captured, seal_base, vet_repository, write_patch,
};
