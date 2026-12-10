//! [`RoleLauncher`]: how this node starts the headless role of one `Remote`
//! session, and the streams it hands back.
//!
//! A launcher reports which isolation levels it can start and starts the
//! role confined at one of them. The role's standard output is read as
//! [`RemoteRoleLine`](systemprompt_models::sessions::RemoteRoleLine)s and its
//! standard input takes
//! [`RemoteRoleControl`](systemprompt_models::sessions::RemoteRoleControl)s;
//! the [`RoleGuard`] keeps the process (and whatever it was issued) alive
//! until the pump finishes it, waiting for a role that was asked to stop or
//! killing at once one that broke a bound ([`RoleEnd`]).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_identifiers::engine::SessionId as EngineSessionId;
use systemprompt_identifiers::{AgentName, ContextId, ModelId, PluginId, UserId};
use systemprompt_models::ai::{ApprovalStance, EffortLevel};
use systemprompt_models::sessions::{
    AgentOverrideSpec, EngineChangedPayload, ModeAvailability, RemoteIsolation,
};
use tokio::io::{AsyncBufRead, AsyncWrite};

use super::config::RoleLimits;
use super::error::{RemoteStartError, RoleNotRevoked};

/// One role to start.
///
/// Whose session it is, the agent it runs (`agent`) and, for a role that runs
/// the engine's `plan` agent, the agent the session continues as once the
/// person accepts the plan (`resume_agent`, absent for the engine's own
/// choice: the session's last other agent, then the default), what it is
/// asked, the session's own directories and bounds, the model the start chose
/// (`model`, absent for the agent's own), the effort level it chose (`effort`,
/// absent for the session's), the approval stance its session takes
/// (`approval`, absent on a re-launch and for the session's own: the engine
/// session keeps it), the engine session a re-launched role re-opens
/// (`resume`, absent for a first start), and the text that replaces the
/// agent's own prompt for this owner (`agent_prompt`, absent when no
/// [`AgentPromptSource`] is registered or it has none), and the owner's
/// override of the agent (`agent_override`, absent when no
/// [`AgentOverrideSource`] is registered or it has none), and the deferred
/// tools (wildcard patterns) its session loads from the first prompt on
/// (`activate`, empty on a re-launch: the session keeps what it loaded), and
/// the plugin the role's governance hook token is minted for (`hook_plugin`,
/// absent when the instance names no governance plugin), and the session's
/// engine changes from its latest baseline on, read from its record, that a
/// re-launched role is handed so it never reads the record itself
/// (`engine_changes`, absent for a first start and when they could not be
/// read).
#[derive(Debug, Clone, Copy)]
pub struct RoleLaunch<'a> {
    pub context_id: &'a ContextId,
    pub owner: &'a UserId,
    pub agent: &'a AgentName,
    pub resume_agent: Option<&'a AgentName>,
    pub prompt: &'a str,
    pub model: Option<&'a ModelId>,
    pub effort: Option<&'a EffortLevel>,
    pub approval: Option<ApprovalStance>,
    pub root: &'a Path,
    pub workspace: &'a Path,
    pub data_root: &'a Path,
    pub isolation: RemoteIsolation,
    pub process: RoleLimits,
    pub wall_clock: Duration,
    pub resume: Option<&'a EngineSessionId>,
    pub agent_prompt: Option<&'a str>,
    pub agent_override: Option<&'a AgentOverrideSpec>,
    pub activate: &'a [String],
    pub hook_plugin: Option<&'a PluginId>,
    pub engine_changes: Option<&'a [EngineChangedPayload]>,
}

/// How the pump finishes a started role: `Exit` waits for a role that ended
/// or was asked to within a grace; `Kill` kills at once the whole process tree
/// of a role that broke a bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleEnd {
    Exit,
    Kill,
}

/// What finishes a started role: waits for or stops its process and
/// releases what was issued to it, saying when that release failed.
///
/// Held as `Box<dyn RoleGuard>`, so it uses `#[async_trait]`.
#[async_trait]
pub trait RoleGuard: Send {
    async fn finish(self: Box<Self>, end: RoleEnd) -> Result<(), RoleNotRevoked>;
}

/// A started role's streams and its guard.
pub struct RoleProcess {
    pub output: Box<dyn AsyncBufRead + Send + Unpin>,
    pub input: Box<dyn AsyncWrite + Send + Unpin>,
    pub guard: Box<dyn RoleGuard>,
}

impl std::fmt::Debug for RoleProcess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RoleProcess").finish_non_exhaustive()
    }
}

/// Starts the headless role of a `Remote` session at an isolation level.
///
/// Held as `Arc<dyn RoleLauncher>`, so it uses `#[async_trait]`.
#[async_trait]
pub trait RoleLauncher: Send + Sync {
    fn isolation(&self, level: RemoteIsolation) -> ModeAvailability;

    async fn start(&self, launch: RoleLaunch<'_>) -> Result<RoleProcess, RemoteStartError>;
}

pub type DynRoleLauncher = Arc<dyn RoleLauncher>;

/// An owner's own prompt text for an agent a role runs.
///
/// It replaces the prompt the agent is defined with. The governance, rules,
/// skills and environment blocks of the role's system prompt are unchanged.
///
/// Read at every launch of a role, so a change applies from the next turn.
/// `None` keeps the agent's own prompt. Held as `Arc<dyn AgentPromptSource>`,
/// so it uses `#[async_trait]`.
#[async_trait]
pub trait AgentPromptSource: Send + Sync {
    async fn agent_prompt(&self, owner: &UserId, agent: &AgentName) -> Option<String>;
}

pub type DynAgentPromptSource = Arc<dyn AgentPromptSource>;

/// What one owner changes about one agent for the roles it runs for them:
/// its prompt, its model, and the skills and MCP servers it may use. A set
/// prompt wins over the one an [`AgentPromptSource`] names.
///
/// Read at every launch of a role, so a change applies from the next turn.
/// `None` leaves the agent as it is defined. Held as
/// `Arc<dyn AgentOverrideSource>`, so it uses `#[async_trait]`.
#[async_trait]
pub trait AgentOverrideSource: Send + Sync {
    async fn agent_override(&self, owner: &UserId, agent: &AgentName) -> Option<AgentOverrideSpec>;
}

pub type DynAgentOverrideSource = Arc<dyn AgentOverrideSource>;
