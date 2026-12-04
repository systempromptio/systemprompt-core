//! Where a tool execution was observed, and how surely its rows were joined.
//!
//! Every tool call the platform records is seen from one vantage point.
//! [`ExecutionSource`] names that vantage point on the execution row so an
//! operator can tell a server-observed run from a client-reported one. A
//! host-owned host's hook is named by its host id (`hook_<id>`, hyphens
//! written as underscores), so a host a composition declares needs no core
//! edit. [`Correlation`] states whether the execution was joined to its
//! intent and artifact by an exact key or by inference — an inferred join is
//! a visible state, never a silent match.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use systemprompt_identifiers::HostId;

use crate::bridge::host::{HookFamily, HostDescriptor};

const HOOK_PREFIX: &str = "hook_";

/// The vantage point the platform saw a tool result from.
///
/// In-process executor, the HTTP proxy tapping an external server, a
/// `tool_result` block replayed in a `/v1/messages` history, or a client
/// host's tool-completion hook (`PostToolUse` for Claude Code and Cowork;
/// `OpenCode`'s own hook; the hook a host-owned host reports). The stored
/// strings are the `source` CHECK of `mcp_tool_executions` and
/// `mcp_artifacts`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExecutionSource {
    InProcess,
    Proxy,
    Gateway,
    HookClaudeCode,
    HookOpenCode,
    HookHost(HookHostSource),
}

/// The hook of a host-owned host, with its stored `hook_<id>` form.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HookHostSource {
    host: HostId,
    stored: String,
}

impl HookHostSource {
    #[must_use]
    pub fn new(host: HostId) -> Self {
        let stored = format!("{HOOK_PREFIX}{}", host.as_str().replace('-', "_"));
        Self { host, stored }
    }

    #[must_use]
    pub const fn host(&self) -> &HostId {
        &self.host
    }
}

impl ExecutionSource {
    pub const FIXED: [Self; 5] = [
        Self::InProcess,
        Self::Proxy,
        Self::Gateway,
        Self::HookClaudeCode,
        Self::HookOpenCode,
    ];

    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::InProcess => "in_process",
            Self::Proxy => "proxy",
            Self::Gateway => "gateway",
            Self::HookClaudeCode => "hook_claude_code",
            Self::HookOpenCode => "hook_opencode",
            Self::HookHost(source) => &source.stored,
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        if let Some(fixed) = Self::FIXED.into_iter().find(|s| s.as_str() == value) {
            return Some(fixed);
        }
        let host = value.strip_prefix(HOOK_PREFIX)?.replace('_', "-");
        HostId::try_new(host)
            .ok()
            .map(|host| Self::HookHost(HookHostSource::new(host)))
    }

    #[must_use]
    pub const fn is_server_observed(&self) -> bool {
        matches!(self, Self::InProcess | Self::Proxy)
    }

    #[must_use]
    pub fn from_hook_host(host: &HostDescriptor) -> Self {
        match host.hook_family {
            HookFamily::ClaudeHooks => Self::HookClaudeCode,
            HookFamily::OpenCodePlugin => Self::HookOpenCode,
            HookFamily::HostOwned => Self::HookHost(HookHostSource::new(host.id.clone())),
        }
    }
}

impl fmt::Display for ExecutionSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for ExecutionSource {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for ExecutionSource {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown execution source `{raw}`")))
    }
}

impl JsonSchema for ExecutionSource {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "ExecutionSource".into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^(in_process|proxy|gateway|hook_[a-z][a-z0-9_]{0,47})$"
        })
    }
}

/// How a tool result was joined to its invocation.
///
/// `Exact` by a key both sides carried (the client `tool_use_id` or the
/// server `mcp_execution_id`); `Inferred` by session, tool name, payload
/// digest and time — the only option when a client host dropped every id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Correlation {
    Exact,
    Inferred,
}

impl Correlation {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Inferred => "inferred",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "exact" => Some(Self::Exact),
            "inferred" => Some(Self::Inferred),
            _ => None,
        }
    }
}

impl fmt::Display for Correlation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
