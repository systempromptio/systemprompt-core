//! Keys the engine writes into a tool call's stored `metadata` to state what
//! the step did, so a reader need not guess it from the tool's name.
//!
//! [`SKILL`] holds the name of the skill whose instructions the step loaded
//! into the conversation; a step that loaded none carries no such key.
//!
//! [`RECALL`] (`true`) marks a step that read shared memory. The engine
//! does not decide it: an MCP server declares it for a tool under the
//! [`STEP_META_KEY`] object of the tool's `_meta`, and every completed step
//! of that tool carries it. A server may declare other scalar keys the same
//! way, within the bounds in [`crate::mcp::step_metadata`]. A server may
//! never declare a key a core reader takes meaning from: [`SKILL`],
//! `denied` with its `reason` and `feedback`, `session_id`, `agent`,
//! `todos`, or the MCP step's own `server`, `tool`, `title`,
//! `truncated` and `structured`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub use crate::mcp::step_metadata::{RECALL, STEP_META_KEY};

pub const SKILL: &str = "skill";
