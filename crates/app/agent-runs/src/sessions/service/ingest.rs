//! The ingest of a local session's log published by the device that runs it.
//!
//! Publishing is off unless the instance admits it. The first upload of a
//! session creates its device-reported record from the `session_opened`
//! event at position 0, which must name the calling device, a local mode and
//! the agent. After that only the record's own device and owner may publish,
//! and only while the record has not ended. A record another device or user
//! holds is answered exactly as an absent one whose upload does not open it
//! (`PublishUnopened`), so its existence is not disclosed; the server log
//! keeps the distinction. Under the record's row lock the upload is cut at
//! the instance's cursor:
//! events at or below it are skipped (and must equal what is held), the rest
//! must continue the log with no gap. What remains is recorded through the
//! same path every append takes, and the answer is the highest cursor held.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::ContextId;
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::sessions::{
    PublishAck, PublishBatch, SessionCursor, SessionCustomEvent, SessionEvent,
    SessionOpenedPayload, SessionProvenance, SessionState, WorkspaceSource,
};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::SessionRepository;
use super::super::repository::records::LockedRecord;
use super::convert::{cursor_of, pending_event, position, state_str};
use super::{NewSession, PublishingDevice, SessionService};

const ENDED: [SessionState; 3] = [
    SessionState::Completed,
    SessionState::Cancelled,
    SessionState::Failed,
];

impl SessionService {
    pub async fn ingest(
        &self,
        device: PublishingDevice<'_>,
        context_id: &ContextId,
        batch: &PublishBatch,
    ) -> SessionsResult<PublishAck> {
        if !self.admits_device_sessions {
            return Err(SessionsError::PublishNotAdmitted);
        }
        let mut events = batch.events.clone();
        events.sort_by_key(|event| event.seq);
        let mut tx = self.repo.pool().begin().await?;
        let (locked, created) = match SessionRepository::lock_record(&mut tx, context_id).await? {
            Some(locked) => (locked, false),
            None => {
                self.open_device_session(&mut tx, device, context_id, &events)
                    .await?
            },
        };
        if locked.provenance != "device"
            || locked.user_id != *device.owner
            || locked.device_id.as_ref() != Some(device.device_id)
        {
            tracing::warn!(
                %context_id,
                device_id = %device.device_id,
                "a device published to a session record it does not hold"
            );
            return Err(SessionsError::PublishUnopened(context_id.clone()));
        }
        if ENDED
            .iter()
            .any(|state| state_str(*state) == locked.state.as_str())
        {
            return Err(SessionsError::PublishEnded(context_id.clone()));
        }
        let (next, _) = SessionRepository::find_next_position(&mut tx, context_id).await?;
        let held = (next > 0).then(|| cursor_of(next - 1)).transpose()?;
        let fresh: Vec<&SessionEvent> = events
            .iter()
            .filter(|event| held.is_none_or(|cursor| event.seq > cursor))
            .collect();
        let mut expected = held.map_or(SessionCursor(0), SessionCursor::next);
        for event in &fresh {
            if event.seq != expected {
                return Err(SessionsError::PublishGap {
                    context_id: context_id.clone(),
                    acknowledged: held.map(|cursor| cursor.0),
                });
            }
            expected = expected.next();
        }
        for event in fresh.iter().filter(|event| !(created && event.seq.0 == 0)) {
            self.admit_device_event(context_id, &event.event).await?;
        }
        let pending = events
            .iter()
            .map(pending_event)
            .collect::<SessionsResult<Vec<_>>>()?;
        self.record(&mut tx, context_id, &pending).await?;
        let (next, _) = SessionRepository::find_next_position(&mut tx, context_id).await?;
        let acknowledged = (next > 0).then(|| cursor_of(next - 1)).transpose()?;
        if let Some(through) = acknowledged {
            SessionRepository::update_acknowledged_seq(&mut tx, context_id, position(through)?)
                .await?;
        }
        SessionRepository::update_device_seen(&mut tx, device.device_id, device.owner).await?;
        tx.commit().await?;
        Ok(PublishAck { acknowledged })
    }

    async fn open_device_session(
        &self,
        tx: &mut PgConnection,
        device: PublishingDevice<'_>,
        context_id: &ContextId,
        events: &[SessionEvent],
    ) -> SessionsResult<(LockedRecord, bool)> {
        let Some(first) = events.first() else {
            return Err(SessionsError::PublishUnopened(context_id.clone()));
        };
        if first.seq != SessionCursor(0) {
            return Err(SessionsError::PublishUnopened(context_id.clone()));
        }
        let opened = opening_of(&first.event)
            .filter(|opened| {
                opened.mode.is_local()
                    && opened.provenance
                        == (SessionProvenance::Device {
                            device_id: device.device_id.clone(),
                        })
            })
            .ok_or_else(|| SessionsError::PublishUnopened(context_id.clone()))?;
        let agent = opened
            .agent
            .ok_or_else(|| SessionsError::PublishUnopened(context_id.clone()))?;
        let created = self
            .create_in_tx(
                tx,
                NewSession {
                    context_id,
                    owner: device.owner,
                    agent: &agent,
                    mode: opened.mode,
                    provenance: &opened.provenance,
                    isolation: None,
                    workspace: &WorkspaceSource::None,
                    node_id: None,
                    model: None,
                    effort: None,
                },
            )
            .await?;
        let locked = SessionRepository::lock_record(tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        Ok((locked, created))
    }
}

fn opening_of(event: &AgUiEvent) -> Option<SessionOpenedPayload> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = payload.as_ref() else {
        return None;
    };
    let SessionCustomEvent::SessionOpened(opened) = serde_json::to_value(generic)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()?
    else {
        return None;
    };
    Some(opened)
}
