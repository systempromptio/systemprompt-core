//! What Governance's routines API answers: rows, feed pages and conflicts.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::DeviceOwner;
use crate::model::{DeviceId, RoutineDefinition, RoutineId};

/// A routine as Governance answers it; a tombstone has `deleted` and no
/// definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteRow {
    pub id: RoutineId,
    pub revision: i64,
    pub owner_device: Option<String>,
    pub owner_name: Option<String>,
    // JSON: Governance keeps any JSON here (`{}` for a tombstone); only a decodable one is
    // adopted.
    pub definition: Option<serde_json::Value>,
    pub deleted: bool,
    pub updated_at: String,
}

impl RemoteRow {
    pub fn owner(&self) -> Option<DeviceOwner> {
        let device = DeviceId::try_new(self.owner_device.clone()?).ok()?;
        Some(DeviceOwner {
            device,
            name: self.owner_name.clone().unwrap_or_default(),
        })
    }

    pub fn decoded(&self) -> Option<RoutineDefinition> {
        serde_json::from_value(self.definition.clone()?).ok()
    }

    pub fn updated_ms(&self) -> Option<i64> {
        chrono::DateTime::parse_from_rfc3339(&self.updated_at)
            .ok()
            .map(|at| at.timestamp_millis())
    }

    pub fn holds(&self, definition: &RoutineDefinition) -> bool {
        match (&self.definition, serde_json::to_value(definition)) {
            (Some(held), Ok(sent)) => held == &sent,
            _ => false,
        }
    }
}

/// One page of the change feed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangesPage {
    pub routines: Vec<RemoteRow>,
    pub cursor: String,
    pub more: bool,
}

/// The body of a `409`: the row as Governance holds it now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConflictBody {
    pub current: RemoteRow,
}
