//! The session log: client events after a cursor, appends at their own
//! positions or after the last recorded one, and the transcript part each
//! recorded event derives.
//!
//! An append after the last recorded event leaves out every owner message
//! whose id the transcript already holds, and the transcript's unique index
//! decides a race: an insert that finds the id taken records nothing and the
//! whole append is withdrawn, so a message sent again under its id is
//! recorded once.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, MessageId};
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::sessions::{
    ClientSessionEvent, SessionCursor, SessionCustomEvent, SessionEvent, TurnIndex,
};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::SessionRepository;
use super::super::repository::events::EventRow;
use super::super::repository::records::LockedRecord;
use super::super::repository::transcript::NewPart;
use super::super::transcript::{
    Completion, TEXT_SOURCES, TOOL_CALL_SOURCES, TranscriptPart, completion_of, role_str,
    text_part, tool_call_part, tool_result_part,
};
use super::SessionService;
use super::convert::{
    PendingEvent, cursor_of, custom_event, instance_kept, pending_event, position, reserved_custom,
    turn_of,
};
use super::standing::user_message_start;

impl SessionService {
    pub async fn client_events_after(
        &self,
        context_id: &ContextId,
        after: Option<SessionCursor>,
        limit: i64,
    ) -> SessionsResult<Vec<ClientSessionEvent>> {
        let after = after.map(position).transpose()?.unwrap_or(-1);
        let stored = self
            .repo
            .list_events_after(context_id, after, limit)
            .await?;
        stored
            .into_iter()
            .map(|stored| {
                let raw = SessionEvent {
                    seq: cursor_of(stored.seq)?,
                    turn: turn_of(stored.turn),
                    event: serde_json::from_value(stored.event)?,
                };
                Ok(ClientSessionEvent::project(raw, &self.redaction))
            })
            .collect()
    }

    pub async fn append(
        &self,
        context_id: &ContextId,
        events: &[SessionEvent],
    ) -> SessionsResult<Vec<SessionCursor>> {
        let mut pending = events
            .iter()
            .map(pending_event)
            .collect::<SessionsResult<Vec<_>>>()?;
        pending.sort_by_key(|p| p.row.seq);
        for event in events {
            self.admit_device_event(context_id, &event.event).await?;
        }
        let mut tx = self.repo.pool().begin().await?;
        SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        let recorded = self.record(&mut tx, context_id, &pending).await?;
        tx.commit().await?;
        recorded.into_iter().map(cursor_of).collect()
    }

    pub(super) async fn admit_device_event(
        &self,
        context_id: &ContextId,
        event: &AgUiEvent,
    ) -> SessionsResult<()> {
        let Some((name, call)) = reserved_custom(event) else {
            return Ok(());
        };
        let held = match &call {
            Some(call_id) => self.repo.find_call_holder(call_id).await? == Some(context_id.clone()),
            None => false,
        };
        if held {
            Ok(())
        } else {
            Err(SessionsError::ReservedEvent { name })
        }
    }

    pub async fn append_next(
        &self,
        context_id: &ContextId,
        turn: TurnIndex,
        events: Vec<AgUiEvent>,
    ) -> SessionsResult<Vec<SessionCursor>> {
        let (recorded, _) = self.append_after(context_id, turn, events).await?;
        recorded.into_iter().map(cursor_of).collect()
    }

    pub async fn append_owner_events(
        &self,
        context_id: &ContextId,
        turn: TurnIndex,
        events: Vec<AgUiEvent>,
    ) -> SessionsResult<Vec<MessageId>> {
        let (_, said) = self.append_after(context_id, turn, events).await?;
        Ok(said)
    }

    async fn append_after(
        &self,
        context_id: &ContextId,
        turn: TurnIndex,
        events: Vec<AgUiEvent>,
    ) -> SessionsResult<(Vec<i64>, Vec<MessageId>)> {
        let mut tx = self.repo.pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if !instance_kept(&locked.provenance) {
            return Err(SessionsError::DeviceReported(context_id.clone()));
        }
        let events = Self::without_held_messages(&mut tx, context_id, events).await?;
        if events.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let said: Vec<MessageId> = events
            .iter()
            .filter_map(user_message_start)
            .cloned()
            .collect();
        let (next, _) = SessionRepository::find_next_position(&mut tx, context_id).await?;
        let mut pending = Vec::with_capacity(events.len());
        for (offset, event) in events.into_iter().enumerate() {
            let seq = next + i64::try_from(offset).unwrap_or(i64::MAX);
            pending.push(pending_event(&SessionEvent {
                seq: cursor_of(seq)?,
                turn,
                event,
            })?);
        }
        let recorded = match self.record(&mut tx, context_id, &pending).await {
            Err(SessionsError::MessageHeld(message_id)) => {
                tracing::debug!(%context_id, %message_id, "an owner message the transcript holds is not appended again");
                return Ok((Vec::new(), Vec::new()));
            },
            recorded => recorded?,
        };
        tx.commit().await?;
        Ok((recorded, said))
    }

    pub(crate) async fn append_custom_in_tx(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        locked: &LockedRecord,
        custom: &SessionCustomEvent,
    ) -> SessionsResult<Option<SessionCursor>> {
        if !instance_kept(&locked.provenance) {
            return Ok(None);
        }
        let (next, turn) = SessionRepository::find_next_position(conn, context_id).await?;
        let event = SessionEvent {
            seq: cursor_of(next)?,
            turn: turn_of(turn),
            event: custom_event(custom)?,
        };
        let recorded = self
            .record(conn, context_id, &[pending_event(&event)?])
            .await?;
        recorded.into_iter().next().map(cursor_of).transpose()
    }

    pub(super) async fn record(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        pending: &[PendingEvent],
    ) -> SessionsResult<Vec<i64>> {
        if pending.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<EventRow> = pending.iter().map(|p| p.row.clone()).collect();
        let conflicts = SessionRepository::list_conflicting_seqs(conn, context_id, &rows).await?;
        if let Some(seq) = conflicts.first() {
            return Err(SessionsError::SeqConflict {
                context_id: context_id.clone(),
                seq: cursor_of(*seq)?.0,
            });
        }
        let mut recorded = SessionRepository::insert_events(conn, context_id, &rows).await?;
        recorded.sort_unstable();
        for event in pending
            .iter()
            .filter(|p| recorded.binary_search(&p.row.seq).is_ok())
        {
            self.derive_part(conn, context_id, event).await?;
        }
        if !recorded.is_empty() {
            SessionRepository::update_touched(conn, context_id).await?;
            SessionRepository::notify_appended(conn, context_id).await?;
        }
        Ok(recorded)
    }

    pub(super) async fn derive_part(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        event: &PendingEvent,
    ) -> SessionsResult<()> {
        let Some(completion) = completion_of(&event.event) else {
            return Ok(());
        };
        let part: TranscriptPart = match completion {
            Completion::Text { message_id } => {
                let sources: Vec<String> = TEXT_SOURCES.iter().map(|t| (*t).to_owned()).collect();
                let turn_events =
                    SessionRepository::list_turn_events(conn, context_id, event.row.turn, &sources)
                        .await?;
                text_part(&message_id, &turn_events)
            },
            Completion::ToolCall { tool_call_id } => {
                let sources: Vec<String> =
                    TOOL_CALL_SOURCES.iter().map(|t| (*t).to_owned()).collect();
                let turn_events =
                    SessionRepository::list_turn_events(conn, context_id, event.row.turn, &sources)
                        .await?;
                tool_call_part(&tool_call_id, &turn_events)
            },
            Completion::ToolResult(payload) => tool_result_part(&payload),
        };
        let raw = serde_json::to_value(&part.message)?;
        let client = part.client_message(&self.redaction)?;
        let inserted = SessionRepository::insert_part(
            conn,
            context_id,
            NewPart {
                turn: event.row.turn,
                message_id: &part.message_id,
                role: role_str(part.role),
                kind: part.kind.as_str(),
                call_id: part.call_id.as_ref(),
                part: &raw,
                client_part: &client,
            },
        )
        .await?;
        if inserted {
            Ok(())
        } else {
            Err(SessionsError::MessageHeld(part.message_id))
        }
    }
}
