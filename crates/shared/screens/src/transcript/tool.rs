//! What a tool call shows in its row: the kind of tool, its salient
//! argument, where it stands and how it ended.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::states::{ScreenState, ScreenStates};

/// The tool a call names; any name core does not ship is `External`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Shell,
    Read,
    Write,
    Edit,
    Patch,
    Glob,
    Grep,
    Fetch,
    Todo,
    Task,
    Skill,
    Question,
    External,
}

impl ToolKind {
    #[must_use]
    pub fn of(tool: &str) -> Self {
        match tool {
            "shell" => Self::Shell,
            "read" => Self::Read,
            "write" => Self::Write,
            "edit" => Self::Edit,
            "patch" => Self::Patch,
            "glob" => Self::Glob,
            "grep" => Self::Grep,
            "fetch" => Self::Fetch,
            "todo" => Self::Todo,
            "task" => Self::Task,
            "skill" => Self::Skill,
            "question" => Self::Question,
            _ => Self::External,
        }
    }

    #[must_use]
    pub const fn writes_files(self) -> bool {
        matches!(self, Self::Write | Self::Edit | Self::Patch)
    }
}

/// How a failed call ended: refused by policy or by a rule, rejected by the
/// person (with their feedback), aborted, or an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    PolicyDenied(String),
    RuleDenied(String),
    Rejected(Option<String>),
    Aborted,
    Error(String),
}

/// Where a call stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Pending,
    Running,
    Done,
    Failed(Outcome),
}

/// A tool call's row: its kind and name, salient argument, the title the tool
/// gave it, its phase and how long it ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolSummary {
    pub kind: ToolKind,
    pub name: String,
    pub subject: Option<String>,
    pub title: Option<String>,
    pub phase: Phase,
    pub duration_ms: Option<i64>,
}

/// One item of a todo list a tool call wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoLine {
    pub content: String,
    pub status: TodoProgress,
}

/// Progress of a todo item as its line shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TodoProgress {
    Pending,
    InProgress,
    Completed,
    Cancelled,
}

#[must_use]
pub fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let mut cut: String = text.chars().take(limit).collect();
    cut.push('…');
    cut
}

impl ScreenStates for ToolSummary {
    const STATES: &'static [ScreenState] = &[
        ScreenState::Streaming,
        ScreenState::Denied,
        ScreenState::Error,
        ScreenState::Ready,
    ];

    fn screen_state(&self) -> ScreenState {
        match &self.phase {
            Phase::Pending | Phase::Running => ScreenState::Streaming,
            Phase::Done => ScreenState::Ready,
            Phase::Failed(
                Outcome::PolicyDenied(_) | Outcome::RuleDenied(_) | Outcome::Rejected(_),
            ) => ScreenState::Denied,
            Phase::Failed(Outcome::Aborted | Outcome::Error(_)) => ScreenState::Error,
        }
    }
}
