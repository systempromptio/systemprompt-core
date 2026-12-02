//! What the local backend keeps: routines with their occurrence keys, runs and
//! the outbox.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::OutboxOp;
use crate::model::{
    DeviceId, Nullable, OpenFields, RoutineConversation, RoutineDefinition, RoutineFailure,
    RoutineId, RoutineQuestion, RoutineRunEvent, RoutineRunState, RoutineRunTrigger, RunId,
    SyncAccountId,
};

/// The device that runs a routine: its relay peer id and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceOwner {
    pub device: DeviceId,
    pub name: String,
}

/// The retry of a routine's last failed run, waiting for its time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPending {
    pub due: i64,
    pub attempt: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<RoutineRunEvent>,
}

/// A routine as the local store keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredRoutine {
    pub id: RoutineId,
    pub definition: RoutineDefinition,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub directory: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
    pub updated: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<i64>,
    #[serde(
        default,
        deserialize_with = "crate::model::present",
        skip_serializing_if = "Option::is_none"
    )]
    pub owner: Nullable<DeviceOwner>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<SyncAccountId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrying: Option<RetryPending>,
    #[serde(flatten)]
    pub extra: OpenFields,
}

impl StoredRoutine {
    pub const fn new(id: RoutineId, definition: RoutineDefinition, now: i64) -> Self {
        Self {
            id,
            definition,
            anchor: None,
            directory: None,
            due: None,
            updated: now,
            revision: None,
            owner: None,
            conflict: None,
            account: None,
            reason: None,
            retrying: None,
            extra: OpenFields::new(),
        }
    }

    pub fn runs_on(&self, device: &DeviceId) -> bool {
        match &self.owner {
            None => true,
            Some(None) => false,
            Some(Some(owner)) => &owner.device == device,
        }
    }

    pub fn belongs_to(&self, account: &SyncAccountId) -> bool {
        self.account.as_ref().is_none_or(|own| own == account)
    }
}

/// What a run's session is prompted with, kept until the run ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunPrompt {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill: Option<String>,
}

/// A command run's output, which has no session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRunOutput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log: Option<String>,
}

/// A run as the local store keeps it: the history, which outlives its session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredRun {
    pub id: RunId,
    pub routine: RoutineId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    pub trigger: RoutineRunTrigger,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<RoutineRunEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<i64>,
    pub state: RoutineRunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<i64>,
    pub viewed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<RunPrompt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<StoredRunOutput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<RoutineConversation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<RoutineQuestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<RoutineFailure>,
}

/// Where the feed was read up to, and for which account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncCursor {
    pub account: SyncAccountId,
    pub cursor: String,
}

/// Where an event routine's stream was read up to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventCursor {
    pub key: String,
    pub cursor: String,
}

/// The whole local store: routines, runs newest first, the outbox oldest first.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StoredRoutines {
    pub routines: Vec<StoredRoutine>,
    pub runs: Vec<StoredRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outbox: Option<Vec<OutboxOp>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync: Option<SyncCursor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<BTreeMap<RoutineId, EventCursor>>,
}

impl StoredRoutines {
    pub fn routine(&self, id: &RoutineId) -> Option<&StoredRoutine> {
        self.routines.iter().find(|stored| &stored.id == id)
    }

    pub fn routine_mut(&mut self, id: &RoutineId) -> Option<&mut StoredRoutine> {
        self.routines.iter_mut().find(|stored| &stored.id == id)
    }

    pub fn outbox(&self) -> &[OutboxOp] {
        self.outbox.as_deref().unwrap_or_default()
    }
}
