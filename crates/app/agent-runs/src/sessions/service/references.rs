//! What a session references, read from its log: the fold of its
//! `references_recorded` events up to a position, in the order first
//! recorded, redacted as a streamed event is.
//!
//! The newest [`REFERENCE_SCAN`] such events are read; a session that
//! recorded more keeps the references of the newest ones.
//!
//! A reader that opens the session's stream fresh is sent the list whole as
//! one `references_recorded` event at the snapshot's cursor, so a reader
//! that folds every such event it is sent holds the same list as one that
//! followed the session from its start.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::agui::{AgUiEvent, CustomPayload};
use systemprompt_models::sessions::{
    ArgumentRedaction, ClientSessionEvent, ReferencesRecordedPayload, SessionCursor,
    SessionCustomEvent, SessionEvent, SessionEventName, SessionReference, SessionReferences,
    TurnIndex,
};

use super::super::error::SessionsResult;
use super::SessionService;
use super::convert::{custom_event, position};

pub const REFERENCE_SCAN: i64 = 4096;

fn recorded_of(event: &AgUiEvent) -> Option<ReferencesRecordedPayload> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = payload.as_ref() else {
        return None;
    };
    let custom = serde_json::to_value(generic)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()?;
    match custom {
        SessionCustomEvent::ReferencesRecorded(recorded) => Some(recorded),
        _ => None,
    }
}

impl SessionService {
    pub async fn references(
        &self,
        owner: &UserId,
        context_id: &ContextId,
    ) -> SessionsResult<Vec<SessionReference>> {
        self.owned(owner, context_id).await?;
        self.references_through(context_id, i64::MAX).await
    }

    pub async fn reference_replay(
        &self,
        context_id: &ContextId,
        through: SessionCursor,
    ) -> SessionsResult<Option<ClientSessionEvent>> {
        let references = self
            .references_through(context_id, position(through)?)
            .await?;
        if references.is_empty() {
            return Ok(None);
        }
        let event = custom_event(&SessionCustomEvent::ReferencesRecorded(
            ReferencesRecordedPayload {
                references,
                tool_call_id: None,
            },
        ))?;
        let raw = SessionEvent {
            seq: through,
            turn: TurnIndex::default(),
            event,
        };
        Ok(Some(ClientSessionEvent::project(raw, &self.redaction)))
    }

    pub(super) async fn references_through(
        &self,
        context_id: &ContextId,
        through_seq: i64,
    ) -> SessionsResult<Vec<SessionReference>> {
        let mut stored = self
            .repo
            .list_custom_events_through(
                context_id,
                SessionEventName::ReferencesRecorded.as_str(),
                through_seq,
                REFERENCE_SCAN,
            )
            .await?;
        stored.reverse();
        let mut held = SessionReferences::default();
        for row in stored {
            let event: AgUiEvent = serde_json::from_value(row.event)?;
            if let Some(recorded) = recorded_of(&event) {
                held.record_all(
                    recorded
                        .references
                        .into_iter()
                        .filter_map(SessionReference::admitted),
                );
            }
        }
        let redacted = self
            .redaction
            .redact_value(&serde_json::to_value(held.as_slice())?);
        Ok(serde_json::from_value(redacted)?)
    }
}
