//! The blocks a turn shows and the records inside them: tool calls, changed
//! files, questions, todos, subagents and compactions.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::Serialize;
use systemprompt_identifiers::engine::SessionId;

/// Where one tool call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedToolStatus {
    Running,
    Done,
    Error,
}

/// What a permission request decided for a call, or that one waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedApproval {
    Waiting,
    Granted,
    Rejected,
}

/// One call in a tool group's sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedTool {
    pub id: String,
    pub name: String,
    pub label: String,
    pub status: PairedToolStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<PairedApproval>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

/// How a turn changed a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedFileChange {
    Added,
    Deleted,
    Modified,
}

/// One file of a turn's change card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedDiffFile {
    pub file: String,
    pub additions: u64,
    pub deletions: u64,
    pub status: PairedFileChange,
}

/// One choice a question offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedChoice {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// One question of a question card; `key` names its answer, and `plan` is the
/// text of the plan it asks about, when it asks about one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedQuestion {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    pub question: String,
    pub options: Vec<PairedChoice>,
    pub multiple: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
}

/// Where a subagent card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedSubagentState {
    Running,
    Background,
    Completed,
    Error,
}

/// Progress of one todo line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PairedTodoStatus {
    Pending,
    InProgress,
    Completed,
    Cancelled,
}

/// One line of the session's latest todo list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct PairedTodo {
    pub content: String,
    pub status: PairedTodoStatus,
}

/// Where a compaction stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedCompaction {
    Running,
    Completed,
    Failed,
}

/// Who started a compaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedCompactionReason {
    Auto,
    Manual,
}

/// Where a question card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum PairedQuestionStatus {
    Pending,
    Answered,
    Cancelled,
}

/// One thing a turn shows, after the grouping rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Enum)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PairedBlock {
    Text {
        text: String,
        streaming: bool,
    },
    Reasoning {
        text: String,
        running: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<i64>,
    },
    ToolGroup {
        tools: Vec<PairedTool>,
        running: u32,
        failed: u32,
    },
    DiffSummary {
        files: Vec<PairedDiffFile>,
        additions: u64,
        deletions: u64,
    },
    Subagent {
        id: String,
        #[serde(rename = "sessionID", skip_serializing_if = "Option::is_none")]
        session_id: Option<SessionId>,
        agent: String,
        description: String,
        state: PairedSubagentState,
        #[serde(skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    Todos {
        items: Vec<PairedTodo>,
        done: u32,
        total: u32,
    },
    Compaction {
        status: PairedCompaction,
        reason: PairedCompactionReason,
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
    },
    Retry {
        attempt: u32,
        at: i64,
        message: String,
    },
    Error {
        message: String,
        code: String,
    },
    Question {
        id: String,
        #[serde(rename = "formID", skip_serializing_if = "Option::is_none")]
        form_id: Option<String>,
        status: PairedQuestionStatus,
        questions: Vec<PairedQuestion>,
        #[serde(skip_serializing_if = "Option::is_none")]
        answers: Option<Vec<Vec<String>>>,
    },
    Permission {
        id: String,
        action: String,
        resources: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        message: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tool: Option<String>,
    },
    Unknown {
        label: String,
    },
}
