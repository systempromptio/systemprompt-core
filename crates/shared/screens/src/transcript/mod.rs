//! The transcript: what a tool call shows in its row and the todo lines it
//! wrote.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod tool;

pub use tool::{Outcome, Phase, TodoLine, TodoProgress, ToolKind, ToolSummary, truncate};
