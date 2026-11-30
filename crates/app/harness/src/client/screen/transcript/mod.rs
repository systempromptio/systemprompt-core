//! The transcript: order-keeping edits to a session's messages and their
//! parts with the effect each edit had, and what a tool call shows in its
//! row.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod edit;
mod tool;

pub use edit::{
    ModelEffect, append_delta, message_mut, remove_by, remove_message, remove_part, upsert_message,
    upsert_part,
};
pub use systemprompt_screens::transcript::{
    Outcome, Phase, TodoLine, TodoProgress, ToolKind, ToolSummary, truncate,
};
pub use tool::{
    child_session, exit_code, metadata, metadata_text, output, summarize, todo_progress, todos,
};
