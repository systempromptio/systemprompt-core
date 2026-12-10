//! A device's index of its own sessions: for each device-reported record of
//! the device and its owner, the rows (not the messages) of the sessions it
//! holds, so the device can list its earlier sessions at start and load each
//! one's content only when it is opened.
//!
//! The selection is the log's: per record, from its latest baseline on, the
//! latest `engine_changed` event of each project and session row id. A row
//! whose latest change removes it is left out. The changes are returned in
//! log order with the project first and are not flagged `baseline`: they
//! restate rows, not a whole session.
//!
//! At most [`DEVICE_INDEX_RECORDS`] records, the most recently updated, and
//! [`DEVICE_INDEX_ROWS`] row changes across them are read; a device with more
//! lists the ones read.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{
    DeviceEngineIndex, DeviceEngineSession, EngineChangedPayload, SessionEventName,
};

use super::change_of;
use crate::sessions::error::{SessionsError, SessionsResult};
use crate::sessions::repository::{IndexBound, IndexedChange};
use crate::sessions::service::{PublishingDevice, SessionService};

pub const DEVICE_INDEX_RECORDS: i64 = 500;
pub const DEVICE_INDEX_ROWS: i64 = 20_000;

const PROJECT_UPDATED: &str = "project_updated";
const REMOVALS: [&str; 2] = ["project_deleted", "session_deleted"];

type Indexed = BTreeMap<ContextId, Vec<(i64, EngineChangedPayload)>>;

fn kind_of(changed: &EngineChangedPayload) -> Option<&str> {
    changed.change.as_ref()?.get("change")?.as_str()
}

fn index_one(indexed: &mut Indexed, row: IndexedChange) -> SessionsResult<()> {
    let event: AgUiEvent = serde_json::from_value(row.event)?;
    let changed = change_of(event).ok_or_else(|| SessionsError::Corrupt {
        column: "session_events.event",
        value: row.seq.to_string(),
    })?;
    match kind_of(&changed) {
        Some(kind) if !REMOVALS.contains(&kind) => {},
        _ => return Ok(()),
    }
    let changed = EngineChangedPayload {
        baseline: false,
        ..changed
    };
    indexed
        .entry(row.context_id)
        .or_default()
        .push((row.seq, changed));
    Ok(())
}

fn session_of(
    context_id: ContextId,
    mut changes: Vec<(i64, EngineChangedPayload)>,
) -> DeviceEngineSession {
    changes.sort_by_key(|(seq, changed)| (kind_of(changed) != Some(PROJECT_UPDATED), *seq));
    DeviceEngineSession {
        context_id,
        changes: changes.into_iter().map(|(_, changed)| changed).collect(),
    }
}

impl SessionService {
    pub async fn device_engine_index(
        &self,
        device: PublishingDevice<'_>,
    ) -> SessionsResult<DeviceEngineIndex> {
        self.admitted()?;
        let bound = IndexBound {
            records: DEVICE_INDEX_RECORDS,
            rows: DEVICE_INDEX_ROWS,
        };
        let rows = self
            .repo
            .list_device_index_changes(
                (device.owner, device.device_id),
                SessionEventName::EngineChanged.as_str(),
                bound,
            )
            .await?;
        if i64::try_from(rows.len()).is_ok_and(|read| read >= DEVICE_INDEX_ROWS) {
            tracing::warn!(
                device_id = %device.device_id,
                rows = rows.len(),
                "a device's session index reached its row bound; the rest is left out"
            );
        }
        let mut indexed = Indexed::new();
        for row in rows {
            index_one(&mut indexed, row)?;
        }
        Ok(DeviceEngineIndex {
            sessions: indexed
                .into_iter()
                .map(|(context_id, changes)| session_of(context_id, changes))
                .collect(),
        })
    }
}
