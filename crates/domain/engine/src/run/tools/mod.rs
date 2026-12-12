//! Tools as the engine runs them.
//!
//! The per-agent registry, the permission gate, the engine's own tools (task,
//! skill, `tool_search`), deferred tool loading, the MCP adapter, the hooks
//! tools call back into, and the environment a session's tools run in.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub(crate) mod asks;
pub(crate) mod deferred;
pub(crate) mod exec;
pub(crate) mod fetch_relay;
pub(crate) mod gate;
pub(crate) mod hooks;
pub(crate) mod mcp;
pub(crate) mod outcome;
pub(crate) mod progress;
pub(crate) mod registry;
pub(crate) mod search;
pub(crate) mod skill;
pub(crate) mod task;
pub(crate) mod widen;
