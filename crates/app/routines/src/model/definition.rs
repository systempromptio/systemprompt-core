//! What the user edits: a routine's definition and its triggers.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::OpenFields;

/// What a routine does when it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RoutineInstructions {
    Prompt {
        text: String,
    },
    Skill {
        skill: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    Agent {
        agent: String,
        input: String,
    },
    Command {
        command: String,
    },
}

/// The kind of a routine's instructions, as capabilities list them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstructionKind {
    Prompt,
    Skill,
    Agent,
    Command,
}

impl RoutineInstructions {
    pub const fn kind(&self) -> InstructionKind {
        match self {
            Self::Prompt { .. } => InstructionKind::Prompt,
            Self::Skill { .. } => InstructionKind::Skill,
            Self::Agent { .. } => InstructionKind::Agent,
            Self::Command { .. } => InstructionKind::Command,
        }
    }
}

/// A five-field cron read in an IANA zone, with an optional window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineSchedule {
    pub cron: String,
    pub timezone: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<u32>,
}

/// Runs once at `at`, then the routine is finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineOnce {
    pub at: i64,
}

/// Runs on each event an MCP server pushes of type `event`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineEvent {
    pub server: String,
    pub event: String,
    // JSON: the subscription arguments are the MCP server's own, with no schema to derive from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<BTreeMap<String, serde_json::Value>>,
}

/// A command run before each automatic run; exit 0 lets the run start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineCheck {
    pub command: String,
}

/// A failed run is tried again up to `attempts` times, `minutes` apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineRetry {
    pub attempts: u32,
    pub minutes: u32,
}

/// The ways a routine runs by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutineTrigger {
    Schedule,
    Once,
    Event,
}

/// The template a routine was activated from, at the revision it follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineTemplateRef {
    pub id: String,
    pub revision: i64,
}

/// What the user edits; `schedule`, `once` and `event` exclude each other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineDefinition {
    pub name: String,
    pub instructions: RoutineInstructions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<RoutineSchedule>,
    pub enabled: bool,
    // JSON: backend fields keyed by the backend's own Field.key, declared at runtime by its
    // capabilities.
    pub options: BTreeMap<String, serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<RoutineTemplateRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub once: Option<RoutineOnce>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<RoutineEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<RoutineCheck>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<RoutineRetry>,
    #[serde(flatten)]
    pub extra: OpenFields,
}

impl RoutineDefinition {
    pub fn trigger(&self) -> Option<RoutineTrigger> {
        if self.once.is_some() {
            return Some(RoutineTrigger::Once);
        }
        if self.event.is_some() {
            return Some(RoutineTrigger::Event);
        }
        self.schedule.as_ref().map(|_| RoutineTrigger::Schedule)
    }

    pub fn option_str(&self, key: &str) -> Option<&str> {
        self.options.get(key).and_then(serde_json::Value::as_str)
    }
}
