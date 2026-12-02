//! A routine as a backend reports it, and the failures backends answer with.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    BackendId, OpenFields, RoutineCapabilities, RoutineConversation, RoutineDefinition, RoutineId,
    RoutineRun, RunId,
};

/// A routine, addressed by its backend and that backend's own id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RoutineRef {
    pub backend: BackendId,
    pub id: RoutineId,
}

/// A run, addressed by its backend and that backend's own id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RunRef {
    pub backend: BackendId,
    pub id: RunId,
}

/// Where a local routine runs: the device that owns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineOwner {
    pub label: String,
    pub online: bool,
    pub here: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unclaimed: Option<bool>,
}

/// Whether a routine is switched on, ended or broken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutineStatus {
    Active,
    Paused,
    Finished,
    Error,
}

/// A routine as its backend reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    #[serde(rename = "ref")]
    pub reference: RoutineRef,
    pub definition: RoutineDefinition,
    pub state: RoutineStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<RoutineRun>,
    pub unread: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<RoutineOwner>,
    pub conversation: RoutineConversation,
    pub updated: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<i64>,
    #[serde(flatten)]
    pub extra: OpenFields,
}

/// What a backend reports to `watch`: the routine that changed, and the run
/// when a run did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutineChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub routine: Option<RoutineRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RoutineRun>,
}

/// What every window is told after each change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutinesState {
    pub backends: Vec<RoutineCapabilities>,
    pub routines: Vec<Routine>,
}

/// The code of a backend's failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RoutineFailureCode {
    SignedOut,
    Unreachable,
    Invalid,
    Quota,
    Conflict,
    NotFound,
    Unsupported,
    Failed,
}

/// A backend's failure, as data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineFailure {
    pub code: RoutineFailureCode,
    pub message: String,
    pub retryable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, String>>,
}
