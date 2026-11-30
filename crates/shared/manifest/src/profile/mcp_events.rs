//! `mcp_events:` — the limits a hosted MCP server applies to `events/stream`
//! subscriptions (SEP-3415).
//!
//! A stream is closed cleanly at `max_stream_lifetime_secs`, so a subscriber
//! reconnects from its cursor with a current credential. `heartbeat_secs` is
//! the interval granted when the subscriber suggests none and the ceiling for
//! one it does suggest. `max_streams_per_user` caps one person's open streams
//! on one server, and `max_streams_per_service_account` caps a service
//! account's, which holds one stream per automation it owns.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const MIN_HEARTBEAT_SECS: u64 = 5;
pub const MAX_HEARTBEAT_SECS: u64 = 60;

/// The `mcp_events:` profile block; every field has a default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct McpEventsProfile {
    #[serde(default = "default_heartbeat_secs")]
    pub heartbeat_secs: u64,
    #[serde(default = "default_max_stream_lifetime_secs")]
    pub max_stream_lifetime_secs: u64,
    #[serde(default = "default_max_streams_per_user")]
    pub max_streams_per_user: u32,
    #[serde(default = "default_max_streams_per_service_account")]
    pub max_streams_per_service_account: u32,
}

impl Default for McpEventsProfile {
    fn default() -> Self {
        Self {
            heartbeat_secs: default_heartbeat_secs(),
            max_stream_lifetime_secs: default_max_stream_lifetime_secs(),
            max_streams_per_user: default_max_streams_per_user(),
            max_streams_per_service_account: default_max_streams_per_service_account(),
        }
    }
}

impl McpEventsProfile {
    #[must_use]
    pub fn heartbeat(&self) -> Duration {
        Duration::from_secs(
            self.heartbeat_secs
                .clamp(MIN_HEARTBEAT_SECS, MAX_HEARTBEAT_SECS),
        )
    }

    #[must_use]
    pub const fn max_stream_lifetime(&self) -> Duration {
        Duration::from_secs(self.max_stream_lifetime_secs)
    }
}

const fn default_heartbeat_secs() -> u64 {
    30
}

const fn default_max_stream_lifetime_secs() -> u64 {
    3600
}

const fn default_max_streams_per_user() -> u32 {
    32
}

const fn default_max_streams_per_service_account() -> u32 {
    256
}
