//! The `remote:` profile block: the operator's switch for the `Remote`
//! execution mode, the cgroup v2 directory delegated to this server, and the
//! per-user and per-node caps on concurrent `Remote` sessions.
//!
//! `Remote` is off unless the operator sets `enabled: true`. A node that
//! enables it without naming `cgroup_parent` still refuses every `Remote`
//! start: without a delegated parent no process limit holds on a role's tree.
//!
//! `per_user_sessions` bounds the `Remote` sessions one person holds at once
//! (running, awaiting approval or idle) and `per_node_sessions` the roles this
//! node runs at once. Absent, they are
//! [`RemoteProfile::DEFAULT_PER_USER_SESSIONS`] and
//! [`RemoteProfile::DEFAULT_PER_NODE_SESSIONS`]; each must be at least one and
//! at most [`RemoteProfile::MAX_SESSIONS`], and the per-user cap cannot exceed
//! the per-node one. Every other `Remote` value (isolation level, wall
//! clock, bounds) stays the agent-runs member's provisional one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The `remote:` profile block; absent means `Remote` is off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoteProfile {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub cgroup_parent: Option<PathBuf>,
    #[serde(default = "default_per_user_sessions")]
    pub per_user_sessions: u32,
    #[serde(default = "default_per_node_sessions")]
    pub per_node_sessions: u32,
}

impl RemoteProfile {
    pub const DEFAULT_PER_USER_SESSIONS: u32 = 2;
    pub const DEFAULT_PER_NODE_SESSIONS: u32 = 8;
    pub const MAX_SESSIONS: u32 = 256;

    #[must_use]
    pub fn validation_errors(&self) -> Vec<String> {
        let mut errors = Vec::new();
        for (name, value) in [
            ("remote.per_user_sessions", self.per_user_sessions),
            ("remote.per_node_sessions", self.per_node_sessions),
        ] {
            if !(1..=Self::MAX_SESSIONS).contains(&value) {
                errors.push(format!(
                    "{name} must be between 1 and {} (got {value})",
                    Self::MAX_SESSIONS
                ));
            }
        }
        if self.per_user_sessions > self.per_node_sessions {
            errors.push(format!(
                "remote.per_user_sessions ({}) must not exceed remote.per_node_sessions ({})",
                self.per_user_sessions, self.per_node_sessions
            ));
        }
        errors
    }
}

impl Default for RemoteProfile {
    fn default() -> Self {
        Self {
            enabled: false,
            cgroup_parent: None,
            per_user_sessions: Self::DEFAULT_PER_USER_SESSIONS,
            per_node_sessions: Self::DEFAULT_PER_NODE_SESSIONS,
        }
    }
}

const fn default_per_user_sessions() -> u32 {
    RemoteProfile::DEFAULT_PER_USER_SESSIONS
}

const fn default_per_node_sessions() -> u32 {
    RemoteProfile::DEFAULT_PER_NODE_SESSIONS
}
