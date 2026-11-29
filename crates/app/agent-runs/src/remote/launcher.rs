//! [`RoleLauncher`]: how this node starts the headless role of one `Remote`
//! session, and the streams it hands back.
//!
//! A launcher reports which isolation levels it can start and starts the
//! role confined at one of them. The role's standard output is read as
//! [`RemoteRoleLine`](systemprompt_models::sessions::RemoteRoleLine)s and its
//! standard input takes
//! [`RemoteRoleControl`](systemprompt_models::sessions::RemoteRoleControl)s;
//! the [`RoleGuard`] keeps the process (and whatever it was issued) alive
//! until the pump finishes it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use systemprompt_identifiers::{AgentName, ContextId, UserId};
use systemprompt_models::sessions::{ModeAvailability, RemoteIsolation};
use tokio::io::{AsyncBufRead, AsyncWrite};

use super::config::RoleLimits;
use super::error::{RemoteStartError, RoleNotRevoked};

/// One role to start: whose session it is, what it is asked, and the
/// session's own directories and bounds.
#[derive(Debug, Clone, Copy)]
pub struct RoleLaunch<'a> {
    pub context_id: &'a ContextId,
    pub owner: &'a UserId,
    pub agent: &'a AgentName,
    pub prompt: &'a str,
    pub root: &'a Path,
    pub workspace: &'a Path,
    pub data_root: &'a Path,
    pub isolation: RemoteIsolation,
    pub process: RoleLimits,
    pub wall_clock: Duration,
}

/// What finishes a started role: waits for or stops its process and
/// releases what was issued to it, saying when that release failed.
///
/// Held as `Box<dyn RoleGuard>`, so it uses `#[async_trait]`.
#[async_trait]
pub trait RoleGuard: Send {
    async fn finish(self: Box<Self>) -> Result<(), RoleNotRevoked>;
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
