//! A run of a routine and where its conversation is read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::{OpenFields, QuestionId, RoutineRef, RunRef};

/// Where a run's conversation is read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RoutineConversation {
    Session {
        server: String,
        session: String,
        anchor: String,
    },
    Transcript,
    External {
        url: String,
    },
    None,
}

/// Where a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutineRunState {
    Queued,
    Running,
    Ok,
    Late,
    Failed,
    Blocked,
    Missed,
    Skipped,
    Cancelled,
}

impl RoutineRunState {
    pub const fn finished(self) -> bool {
        !matches!(self, Self::Queued | Self::Running)
    }
}

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoutineRunTrigger {
    Schedule,
    Manual,
    CatchUp,
    Once,
    Event,
    Retry,
}

/// What a running run asks the user, and waits for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineQuestion {
    pub id: QuestionId,
    pub text: String,
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
}

/// The MCP event that started a run, by the server's event id and its time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineRunEvent {
    pub id: String,
    pub at: i64,
}

/// A cost in a currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineCost {
    pub amount: serde_json::Number,
    pub currency: String,
}

/// One run of a routine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineRun {
    #[serde(rename = "ref")]
    pub reference: RunRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine: Option<RoutineRef>,
    pub state: RoutineRunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub trigger: RoutineRunTrigger,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<RoutineRunEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<i64>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<RoutineCost>,
    pub unread: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<RoutineQuestion>,
    pub conversation: RoutineConversation,
    #[serde(flatten)]
    pub extra: OpenFields,
}

/// How a transcript run was used.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineUsage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<RoutineCost>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<i64>,
}

/// A run's read-only conversation, for a run whose conversation is
/// `transcript`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineTranscript {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<RoutineUsage>,
}

/// One page of runs, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineRunPage {
    pub items: Vec<RoutineRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}
