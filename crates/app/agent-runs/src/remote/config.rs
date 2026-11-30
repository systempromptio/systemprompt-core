//! [`RemoteRuntimeConfig`]: every provisional value of the `Remote` runtime in
//! one place.
//!
//! The isolation level, the per-user and per-node caps, the wall clock and
//! the approval timeout are decisions reserved to people. Until they are
//! made, [`RemoteRuntimeConfig::provisional`] holds the values the
//! architecture gives: the `Sandbox` floor (the only level a node without a
//! container or virtual-machine launcher can start), two concurrent sessions
//! per user, eight per node, thirty minutes per session, the governance
//! store's fifteen-minute approval timeout, a checkout of at most one GiB
//! that takes at most five minutes per step, and at most one GiB written by
//! the role into its workspace and data root together while it runs.
//!
//! `Remote` is off until its security review is closed:
//! [`RemoteRuntimeConfig::enabled`] is the one switch, `false` in
//! [`RemoteRuntimeConfig::provisional`]. While it is off the mode report
//! offers `Remote` as unavailable with
//! [`ModeUnavailable::NotEnabledOnThisInstance`] and every start is refused
//! with that reason, whatever the launcher could do.
//!
//! `cgroup_parent` names the cgroup v2 directory the operator delegated to
//! this server; each role's process tree gets a leaf of its own under it. A
//! node with none cannot bound a role's tree, so it cannot start `Remote`.
//!
//! The operator sets both in the profile's `remote:` block
//! ([`RemoteProfile`]), applied by [`RemoteRuntimeConfig::with_operator`];
//! no other value moves with it. [`OWED_BEFORE_DEFAULT`] names what the
//! security review still owes, logged whenever an operator switches it on.
//!
//! [`ModeUnavailable::NotEnabledOnThisInstance`]: systemprompt_models::sessions::ModeUnavailable::NotEnabledOnThisInstance
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::time::Duration;

use systemprompt_identifiers::ContextId;
use systemprompt_manifest::profile::RemoteProfile;
use systemprompt_models::sessions::{InstanceModePolicy, RemoteIsolation};

const REMOTE_SESSIONS_DIR: &str = "remote-sessions";
const PROVISIONAL_PER_USER: u32 = 2;
const PROVISIONAL_PER_NODE: u32 = 8;
const PROVISIONAL_WALL_CLOCK: Duration = Duration::from_mins(30);
const PROVISIONAL_APPROVAL_TIMEOUT: Duration = Duration::from_mins(15);
const PROVISIONAL_PROCESSES: u32 = 256;
const PROVISIONAL_MEMORY_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const PROVISIONAL_CHECKOUT_TIMEOUT: Duration = Duration::from_mins(5);
const PROVISIONAL_CHECKOUT_BYTES: u64 = 1024 * 1024 * 1024;
const PROVISIONAL_WRITTEN_BYTES: u64 = 1024 * 1024 * 1024;

pub const OWED_BEFORE_DEFAULT: [&str; 11] = [
    "model calls are made by the role with a narrow token, not in the server's process",
    "no real Remote session has yet run on a node with a delegated cgroup",
    "the written-bytes bound is polled, not a quota on the session root (misses inode exhaustion and bursts between polls)",
    "the per-user cap is checked after the checkout, while a node slot is held",
    "a role can read /api/v1/health/detail",
    "a finished session's workspace stays on disk",
    "the setsid test has not run on a delegated cgroup",
    "an allow is not bound to a hash of its input",
    "the role's root is not minimal (/proc/self/mountinfo shows the node)",
    "an allow-for-session on the widening tool auto-allows later widenings",
    "a storage path with a symlinked component refuses every Remote start",
];

/// Bounds on the processes of one session's role, passed to the sandbox the
/// launcher starts it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RoleLimits {
    pub processes: Option<u32>,
    pub memory_bytes: Option<u64>,
    pub cpu_seconds: Option<u64>,
}

/// Bounds on provisioning one session's repository checkout.
///
/// The checkout runs on the host before the role starts: each of the clone
/// and the copy of its `.git` must finish within `timeout` and stay within
/// `max_bytes` on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckoutLimits {
    pub timeout: Duration,
    pub max_bytes: u64,
}

/// How this node runs `Remote` sessions.
///
/// `sessions_root` holds one directory per session: its workspace, the role's
/// own data root and, for a checkout, the patch it left. `written_bytes` bounds
/// what those two hold together while the role runs; past it the session is
/// ended and its role killed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteRuntimeConfig {
    pub enabled: bool,
    pub cgroup_parent: Option<PathBuf>,
    pub isolation: RemoteIsolation,
    pub modes: InstanceModePolicy,
    pub per_user_sessions: u32,
    pub per_node_sessions: u32,
    pub wall_clock: Duration,
    pub approval_timeout: Duration,
    pub process: RoleLimits,
    pub checkout: CheckoutLimits,
    pub written_bytes: u64,
    pub sessions_root: PathBuf,
}

impl RemoteRuntimeConfig {
    #[must_use]
    pub fn provisional(data_root: &Path) -> Self {
        Self {
            enabled: false,
            cgroup_parent: None,
            isolation: RemoteIsolation::Sandbox,
            modes: InstanceModePolicy::every_mode(),
            per_user_sessions: PROVISIONAL_PER_USER,
            per_node_sessions: PROVISIONAL_PER_NODE,
            wall_clock: PROVISIONAL_WALL_CLOCK,
            approval_timeout: PROVISIONAL_APPROVAL_TIMEOUT,
            process: RoleLimits {
                processes: Some(PROVISIONAL_PROCESSES),
                memory_bytes: Some(PROVISIONAL_MEMORY_BYTES),
                cpu_seconds: Some(PROVISIONAL_WALL_CLOCK.as_secs()),
            },
            checkout: CheckoutLimits {
                timeout: PROVISIONAL_CHECKOUT_TIMEOUT,
                max_bytes: PROVISIONAL_CHECKOUT_BYTES,
            },
            written_bytes: PROVISIONAL_WRITTEN_BYTES,
            sessions_root: data_root.join(REMOTE_SESSIONS_DIR),
        }
    }

    #[must_use]
    pub fn with_operator(mut self, operator: &RemoteProfile) -> Self {
        self.enabled = operator.enabled;
        self.cgroup_parent.clone_from(&operator.cgroup_parent);
        self
    }

    #[must_use]
    pub fn session_root(&self, context_id: &ContextId) -> PathBuf {
        self.sessions_root.join(context_id.as_str())
    }
}
