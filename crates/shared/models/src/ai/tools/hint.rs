//! What an MCP server says about a tool's effects, read from its
//! `readOnlyHint` and `destructiveHint` annotations.
//!
//! The hint is the server's claim and is never trusted to widen access: a
//! consumer may use it only to treat a tool as a write that it would
//! otherwise treat as a read. A tool reads as read-only only when the server
//! says `readOnlyHint: true` and not `destructiveHint: true`; an unannotated
//! tool takes the MCP defaults (`readOnlyHint: false`, `destructiveHint:
//! true`) and is a write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

/// A server's own account of a tool: unmarked, read-only, or a write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToolHint {
    #[default]
    Unmarked,
    ReadOnly,
    Writes,
}

impl McpToolHint {
    #[must_use]
    pub const fn from_annotations(read_only: Option<bool>, destructive: Option<bool>) -> Self {
        match (read_only, destructive) {
            (Some(false), _) | (_, Some(true)) => Self::Writes,
            (Some(true), _) => Self::ReadOnly,
            (None, _) => Self::Unmarked,
        }
    }

    #[must_use]
    pub const fn admits_read(self) -> bool {
        matches!(self, Self::ReadOnly)
    }
}
