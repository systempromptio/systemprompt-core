//! What a backend can do, from which the routine form is painted.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::{BackendId, InstructionKind, RoutineRetry, RoutineTrigger};

/// One choice of a select field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineChoice {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
}

/// The kind of a backend field of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutineFieldKind {
    Text,
    Textarea,
    Number,
    Toggle,
    Select,
    Multiselect,
    Folder,
    Repo,
    List,
    Servers,
    Variables,
}

/// How a select field is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutineFieldDisplay {
    Segmented,
}

/// A field shown only while another field has a value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineFieldWhen {
    pub key: String,
    // JSON: compared with the other field's value, whose type that field's kind decides.
    pub equals: serde_json::Value,
}

/// One backend field of the routine form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineField {
    pub key: String,
    pub section: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    pub kind: RoutineFieldKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<RoutineFieldDisplay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choices: Option<Vec<RoutineChoice>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lookup: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<serde_json::Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<serde_json::Number>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    // JSON: a default of the field's own kind, which only `kind` decides at runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<RoutineFieldWhen>,
}

/// Whether a backend keeps its routines here or remotely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    Local,
    Remote,
}

/// Whether a backend serves requests now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BackendStatus {
    Ready,
    Preparing,
    SignedOut,
    Unreachable,
    Disabled,
}

/// Whether a routine names its agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentPolicy {
    Required,
    Optional,
    None,
}

/// Whether a routine picks its model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelPolicy {
    Choose,
    Agent,
    None,
}

/// How an edit reaches the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditAction {
    InPlace,
    Replace,
}

/// How a reply to a run reaches the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReplyAction {
    InPlace,
    Resume,
    None,
}

/// What a backend lets the user do to a routine and its runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineActions {
    pub edit: EditAction,
    pub reply: ReplyAction,
    pub cancel: bool,
}

/// Whether `starts`, `ends` and `max` apply, and the shortest interval in
/// minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineScheduleRules {
    pub window: bool,
    pub minimum: u32,
}

/// The user's setting for routines that keep running while the app is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineBackground {
    pub enabled: bool,
}

/// The most scheduled routines a backend takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineQuota {
    pub max: u32,
    pub used: u32,
    pub shared: bool,
}

/// What a backend can do; the view enables, disables and paints the form from
/// it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineCapabilities {
    pub backend: BackendId,
    pub kind: BackendKind,
    pub label: String,
    pub status: BackendStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced: Option<bool>,
    pub instructions: Vec<InstructionKind>,
    pub triggers: Vec<RoutineTrigger>,
    pub check: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<RoutineRetry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<RoutineBackground>,
    pub agent: AgentPolicy,
    pub model: ModelPolicy,
    pub schedule: RoutineScheduleRules,
    pub actions: RoutineActions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota: Option<RoutineQuota>,
    pub fields: Vec<RoutineField>,
}
