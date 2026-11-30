//! The `remote:` profile block: the operator's switch for the `Remote`
//! execution mode and the cgroup v2 directory delegated to this server.
//!
//! `Remote` is off unless the operator sets `enabled: true`. A node that
//! enables it without naming `cgroup_parent` still refuses every `Remote`
//! start: without a delegated parent no process limit holds on a role's tree.
//! Every other `Remote` value (isolation level, caps, wall clock, bounds) stays
//! the agent-runs member's provisional one.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The `remote:` profile block; absent means `Remote` is off.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RemoteProfile {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub cgroup_parent: Option<PathBuf>,
}
