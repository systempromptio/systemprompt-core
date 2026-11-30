//! The transcript: what a tool call shows in its row, the todo lines it
//! wrote, and how much of the history is held.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod history;
mod tool;

pub use history::HistoryWindow;
pub use tool::{Outcome, Phase, TodoLine, TodoProgress, ToolKind, ToolSummary, truncate};
