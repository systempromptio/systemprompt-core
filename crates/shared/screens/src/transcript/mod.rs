//! The transcript: what a tool call shows in its row, read from its stored
//! state, the todo lines it wrote, and how much of the history is held.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod history;
mod read;
mod tool;

pub use history::HistoryWindow;
pub use read::{
    child_session, exit_code, metadata, metadata_text, output, summarize, todo_progress, todos,
};
pub use tool::{Outcome, Phase, TodoLine, TodoProgress, ToolKind, ToolSummary, truncate};
