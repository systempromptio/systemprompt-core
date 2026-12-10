//! A session's engine changes as its log holds them: the `engine_changed`
//! events from the latest one flagged `baseline` to the end, in log order,
//! with their bodies. From the start of the log when none is flagged.
//!
//! The read is for the instance and the runtimes it serves, never a client:
//! [`SessionService::engine_changes`] checks no caller, and
//! [`SessionService::device_engine_changes`] answers only the device and
//! owner of a device-reported record, refusing any other record exactly as
//! an upload is refused (`PublishUnopened`), so its existence is not
//! disclosed.
//!
//! At most [`ENGINE_CHANGES_CAP`] changes are read. A session holding more
//! since its latest baseline is refused `EngineChangesOverCap` rather than
//! read in part, since a part of a restatement rebuilds a wrong session. A
//! `Remote` role rebuilt from more than its restate threshold (2,000) writes
//! a fresh baseline in its next turn, so a session reaches the cap only by
//! one turn writing more than 48,000 changes; there is no bound on bytes.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::sessions::{
    EngineChangedPayload, EngineChanges, SessionCustomEvent, SessionEventName,
};

use super::super::error::{SessionsError, SessionsResult};
use super::{PublishingDevice, SessionService};

mod index;

pub use index::{DEVICE_INDEX_RECORDS, DEVICE_INDEX_ROWS};

pub const ENGINE_CHANGES_CAP: usize = 50_000;
const ENGINE_CHANGES_FETCH: i64 = 50_001;

fn change_of(event: AgUiEvent) -> Option<EngineChangedPayload> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = *payload else {
        return None;
    };
    let custom = serde_json::to_value(generic)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()?;
    let SessionCustomEvent::EngineChanged(changed) = custom else {
        return None;
    };
    Some(changed)
}

impl SessionService {
    pub async fn engine_changes(
        &self,
        context_id: &ContextId,
    ) -> SessionsResult<Vec<EngineChangedPayload>> {
        let stored = self
            .repo
            .list_custom_events_from_baseline(
                context_id,
                SessionEventName::EngineChanged.as_str(),
                ENGINE_CHANGES_FETCH,
            )
            .await?;
        if stored.len() > ENGINE_CHANGES_CAP {
            return Err(SessionsError::EngineChangesOverCap {
                context_id: context_id.clone(),
                cap: ENGINE_CHANGES_CAP,
            });
        }
        stored
            .into_iter()
            .map(|row| {
                let event: AgUiEvent = serde_json::from_value(row.event)?;
                change_of(event).ok_or_else(|| SessionsError::Corrupt {
                    column: "session_events.event",
                    value: row.seq.to_string(),
                })
            })
            .collect()
    }

    pub async fn device_engine_changes(
        &self,
        device: PublishingDevice<'_>,
        context_id: &ContextId,
    ) -> SessionsResult<EngineChanges> {
        self.admitted()?;
        let held = self.repo.find_session(context_id).await?;
        let holds = held.is_some_and(|record| {
            record.provenance == "device"
                && record.user_id == *device.owner
                && record.device_id.as_ref() == Some(device.device_id)
        });
        if !holds {
            tracing::warn!(
                %context_id,
                device_id = %device.device_id,
                "a device read the engine changes of a session record it does not hold"
            );
            return Err(SessionsError::PublishUnopened(context_id.clone()));
        }
        Ok(EngineChanges {
            changes: self.engine_changes(context_id).await?,
        })
    }
}
