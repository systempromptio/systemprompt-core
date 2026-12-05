//! [`RemoteRuntimeConfig`]: every provisional value of the `Remote` runtime in
//! one place.
//!
//! The isolation level, the wall clock and the approval timeout are
//! decisions reserved to people. Until they are made,
//! [`RemoteRuntimeConfig::provisional`] holds the values the architecture
//! gives: the `Sandbox` floor (the only level a node without a container or
//! virtual-machine launcher can start), the profile's default per-user and
//! per-node caps (two and eight), thirty minutes per session, the governance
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
//! The operator sets both, the per-user and per-node session caps and how
//! long a released session's state is kept (`released_retention`), in the
//! profile's `remote:` block ([`RemoteProfile`]), applied by
//! [`RemoteRuntimeConfig::with_operator`]; no other value moves with it.
//! `node_id` is this node's stable identity, the runtime's own instance id:
//! a released session's state lives in this node's sessions root, so the
//! record names the node that may re-launch it.
//! [`OWED_BEFORE_DEFAULT`] names what the security review still owes, logged
//! whenever an operator switches it on.
//!
//! [`ModeUnavailable::NotEnabledOnThisInstance`]: systemprompt_models::sessions::ModeUnavailable::NotEnabledOnThisInstance
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};
use std::time::Duration;

use systemprompt_identifiers::{ContextId, InstanceId};
use systemprompt_manifest::profile::RemoteProfile;
use systemprompt_models::sessions::{InstanceModePolicy, RemoteIsolation};

const REMOTE_SESSIONS_DIR: &str = "remote-sessions";
const PROVISIONAL_WALL_CLOCK: Duration = Duration::from_mins(30);
const PROVISIONAL_APPROVAL_TIMEOUT: Duration = Duration::from_mins(15);
const PROVISIONAL_PROCESSES: u32 = 256;
const PROVISIONAL_MEMORY_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const PROVISIONAL_CHECKOUT_TIMEOUT: Duration = Duration::from_mins(5);
const PROVISIONAL_CHECKOUT_BYTES: u64 = 1024 * 1024 * 1024;
const PROVISIONAL_WRITTEN_BYTES: u64 = 1024 * 1024 * 1024;

pub const OWED_BEFORE_DEFAULT: &[&str] = &[
    "model calls are made by the role with a narrow token, not in the server's process",
    "no real Remote session has yet run on a node with a delegated cgroup",
    "the written-bytes bound is polled, not a quota on the session root (misses inode exhaustion and bursts between polls)",
    "the setsid test has not run on a delegated cgroup",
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
/// ended and its role killed. A released session's directories stay for
/// `released_retention` before the session is ended.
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
    pub released_retention: Duration,
    pub node_id: InstanceId,
}

impl RemoteRuntimeConfig {
    #[must_use]
    pub fn provisional(data_root: &Path, node_id: InstanceId) -> Self {
        Self {
            enabled: false,
            cgroup_parent: None,
            isolation: RemoteIsolation::Sandbox,
            modes: InstanceModePolicy::every_mode(),
            per_user_sessions: RemoteProfile::DEFAULT_PER_USER_SESSIONS,
            per_node_sessions: RemoteProfile::DEFAULT_PER_NODE_SESSIONS,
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
            released_retention: hours(RemoteProfile::DEFAULT_RELEASED_RETENTION_HOURS),
            node_id,
        }
    }

    #[must_use]
    pub fn with_operator(mut self, operator: &RemoteProfile) -> Self {
        self.enabled = operator.enabled;
        self.cgroup_parent.clone_from(&operator.cgroup_parent);
        self.per_user_sessions = operator.per_user_sessions;
        self.per_node_sessions = operator.per_node_sessions;
        self.released_retention = hours(operator.released_retention_hours);
        self
    }

    pub fn warn_when_enabled(&self) {
        if !self.enabled {
            return;
        }
        tracing::warn!(
            cgroup_parent = ?self.cgroup_parent,
            owed = ?OWED_BEFORE_DEFAULT,
            "Remote is switched on by the profile before its security review is closed"
        );
        if self.cgroup_parent.is_none() {
            tracing::warn!(
                "Remote is switched on with no remote.cgroup_parent: every Remote start is refused"
            );
        }
    }

    #[must_use]
    pub fn session_root(&self, context_id: &ContextId) -> PathBuf {
        self.sessions_root.join(context_id.as_str())
    }
}

fn hours(count: u32) -> Duration {
    Duration::from_hours(u64::from(count))
}
