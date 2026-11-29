//! [`SessionService`]: the session record's read and write API.
//!
//! The service is the only place a session event becomes a client event:
//! every [`ClientSessionEvent`] it returns is built by
//! [`ClientSessionEvent::project`] over the raw log with [`AuditRedaction`].
//!
//! Appends come in two forms. [`SessionService::append`] records events at
//! the positions they carry and is idempotent on `(context_id, seq)`: a
//! device's upload or a runtime's resend records nothing twice.
//! [`SessionService::append_next`] numbers events after the last recorded
//! one, under the record's row lock, and is only for a session the instance
//! runs: a device-reported log holds only what its device reported.
//!
//! The snapshot a client opens a session with covers the log up to its
//! `cursor` exactly. The cursor stops before the first text message or tool
//! call that has started and not ended, and before the first state delta
//! after the state snapshot it serves, so resuming the stream after the
//! cursor shows the client every event the snapshot does not hold, and none
//! that it does.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Duration, Utc};
use serde::de::{DeserializeOwned, IntoDeserializer};
use sqlx::PgConnection;
use systemprompt_identifiers::{AgentName, CallId, ContextId, DeviceId, UserId};
use systemprompt_models::agui::{
    AgUiEvent, AgUiEventType, CustomPayload, GenericCustomPayload, MessagesSnapshotPayload,
};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::sessions::{
    ClientControl, ClientEvent, ClientSessionEvent, DeviceControl, ExecutionMode, RemoteIsolation,
    SessionCursor, SessionCustomEvent, SessionDetail, SessionEvent, SessionEventName,
    SessionListQuery, SessionOpenedPayload, SessionPage, SessionProvenance, SessionState,
    SessionSummary, TurnIndex, WorkspaceSource,
};

use super::error::{SessionsError, SessionsResult};
use super::redaction::AuditRedaction;
use super::repository::control::NewControl;
use super::repository::events::EventRow;
use super::repository::records::{ListFilter, LockedRecord};
use super::repository::transcript::NewPart;
use super::repository::{NewSessionRecord, SessionRepository, SessionRow};
use super::runtime::DynSessionRuntime;
use super::transcript::{
    COMPLETING, Completion, TEXT_SOURCES, TOOL_CALL_SOURCES, TranscriptPart, completion_of,
    role_str, text_part, tool_call_part, tool_result_part,
};

pub const SESSION_EVENT_PAGE: i64 = 500;
const DEFAULT_LIST_LIMIT: u32 = 50;
const MAX_LIST_LIMIT: u32 = 200;
pub const CONTROL_TTL: Duration = Duration::minutes(15);

/// A session to create.
#[derive(Debug, Clone, Copy)]
pub struct NewSession<'a> {
    pub context_id: &'a ContextId,
    pub owner: &'a UserId,
    pub agent: &'a AgentName,
    pub mode: ExecutionMode,
    pub provenance: &'a SessionProvenance,
    pub isolation: Option<RemoteIsolation>,
    pub workspace: &'a WorkspaceSource,
}

/// What a capped start did: created the record, found it already there, or
/// refused because the owner already holds `active` sessions at the cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CappedStart {
    Created,
    Exists,
    AtLimit { active: i64 },
}

/// A session's record with the user who owns it.
#[derive(Debug, Clone)]
pub struct SessionOwner {
    pub owner: UserId,
    pub summary: SessionSummary,
}

/// Where a control command went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlDelivery {
    Queued { seq: u64, expires_at: DateTime<Utc> },
    HandedToRuntime,
}

#[derive(Debug, Clone)]
pub(crate) struct Handoff {
    pub(crate) context_id: ContextId,
    pub(crate) command: DeviceControl,
    pub(crate) sent_by: Option<UserId>,
}

#[derive(Clone)]
pub struct SessionService {
    repo: SessionRepository,
    runtime: Option<DynSessionRuntime>,
    redaction: AuditRedaction,
}

impl std::fmt::Debug for SessionService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionService")
            .field("runtime", &self.runtime.is_some())
            .finish_non_exhaustive()
    }
}

pub(crate) fn parse_text<T: DeserializeOwned>(
    column: &'static str,
    raw: &str,
) -> SessionsResult<T> {
    let text: serde::de::value::StrDeserializer<'_, serde::de::value::Error> =
        raw.into_deserializer();
    T::deserialize(text).map_err(|_unparsable| SessionsError::Corrupt {
        column,
        value: raw.to_owned(),
    })
}

pub(crate) const fn state_str(state: SessionState) -> &'static str {
    match state {
        SessionState::Running => "running",
        SessionState::AwaitingApproval => "awaiting_approval",
        SessionState::Idle => "idle",
        SessionState::Offline => "offline",
        SessionState::Completed => "completed",
        SessionState::Failed => "failed",
        SessionState::Cancelled => "cancelled",
    }
}

const fn isolation_str(isolation: RemoteIsolation) -> &'static str {
    match isolation {
        RemoteIsolation::Sandbox => "sandbox",
        RemoteIsolation::Container => "container",
        RemoteIsolation::MicroVm => "micro_vm",
    }
}

const fn provenance_str(provenance: &SessionProvenance) -> &'static str {
    match provenance {
        SessionProvenance::Instance => "instance",
        SessionProvenance::Device { .. } => "device",
    }
}

fn provenance_of(
    context_id: &ContextId,
    provenance: &str,
    device_id: Option<&DeviceId>,
) -> SessionsResult<SessionProvenance> {
    match (provenance, device_id) {
        ("instance", None) => Ok(SessionProvenance::Instance),
        ("device", Some(device_id)) => Ok(SessionProvenance::Device {
            device_id: device_id.clone(),
        }),
        _ => Err(SessionsError::Corrupt {
            column: "session_records.provenance",
            value: format!("{provenance} for {context_id}"),
        }),
    }
}

pub(crate) fn summary_of(row: &SessionRow) -> SessionsResult<SessionSummary> {
    Ok(SessionSummary {
        context_id: row.context_id.clone(),
        title: row.title.clone(),
        agent: row.agent_name.clone(),
        mode: parse_text("session_records.mode", &row.mode)?,
        provenance: provenance_of(&row.context_id, &row.provenance, row.device_id.as_ref())?,
        state: parse_text("session_records.state", &row.state)?,
        pending_approvals: u32::try_from(row.pending_approvals).unwrap_or(u32::MAX),
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn position(cursor: SessionCursor) -> SessionsResult<i64> {
    i64::try_from(cursor.0)
        .map_err(|_overflow| SessionsError::CursorOutOfRange { position: cursor.0 })
}

fn cursor_of(seq: i64) -> SessionsResult<SessionCursor> {
    u64::try_from(seq)
        .map(SessionCursor)
        .map_err(|_negative| SessionsError::Corrupt {
            column: "session_events.seq",
            value: seq.to_string(),
        })
}

fn turn_of(turn: i32) -> TurnIndex {
    TurnIndex(u32::try_from(turn).unwrap_or(0))
}

fn custom_name_of(event: &AgUiEvent) -> Option<String> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    Some(match payload.as_ref() {
        CustomPayload::Artifact(_) => "artifact".to_owned(),
        CustomPayload::ExecutionStep(_) => "execution_step".to_owned(),
        CustomPayload::SkillLoaded(_) => "skill_loaded".to_owned(),
        CustomPayload::Generic(generic) => generic.name.clone(),
    })
}

#[must_use]
pub fn instance_only(event: &AgUiEvent) -> bool {
    matches!(
        event.event_type(),
        AgUiEventType::StateSnapshot | AgUiEventType::MessagesSnapshot
    ) || custom_name_of(event).is_some_and(|name| SessionEventName::is_reserved(&name))
}

fn reserved_custom(event: &AgUiEvent) -> Option<(String, Option<CallId>)> {
    let AgUiEvent::Custom { payload, .. } = event else {
        return None;
    };
    let CustomPayload::Generic(generic) = payload.as_ref() else {
        return None;
    };
    if !SessionEventName::is_reserved(&generic.name) {
        return None;
    }
    let call = serde_json::to_value(generic)
        .and_then(serde_json::from_value::<SessionCustomEvent>)
        .ok()
        .and_then(|custom| custom.held_call().cloned());
    Some((generic.name.clone(), call))
}

pub(crate) fn custom_event(custom: &SessionCustomEvent) -> SessionsResult<AgUiEvent> {
    let payload: GenericCustomPayload = serde_json::from_value(serde_json::to_value(custom)?)?;
    Ok(AgUiEvent::Custom {
        timestamp: Utc::now(),
        payload: Box::new(CustomPayload::Generic(payload)),
    })
}

struct PendingEvent {
    row: EventRow,
    event: AgUiEvent,
}

fn pending_event(event: &SessionEvent) -> SessionsResult<PendingEvent> {
    Ok(PendingEvent {
        row: EventRow {
            seq: position(event.seq)?,
            turn: i32::try_from(event.turn.0).map_err(|_overflow| SessionsError::Corrupt {
                column: "session_events.turn",
                value: event.turn.0.to_string(),
            })?,
            event_type: event.event.event_type().as_str().to_owned(),
            custom_name: custom_name_of(&event.event),
            event: serde_json::to_value(&event.event)?,
        },
        event: event.event.clone(),
    })
}

impl SessionService {
    #[must_use]
    pub const fn new(repo: SessionRepository, runtime: Option<DynSessionRuntime>) -> Self {
        Self {
            repo,
            runtime,
            redaction: AuditRedaction,
        }
    }

    #[must_use]
    pub const fn repository(&self) -> &SessionRepository {
        &self.repo
    }

    #[must_use]
    pub const fn redaction(&self) -> &AuditRedaction {
        &self.redaction
    }

    pub async fn create(&self, session: NewSession<'_>) -> SessionsResult<bool> {
        let mut tx = self.repo.pool().begin().await?;
        let created = self.create_in_tx(&mut tx, session).await?;
        tx.commit().await?;
        Ok(created)
    }

    pub async fn create_capped(
        &self,
        session: NewSession<'_>,
        limit: u32,
    ) -> SessionsResult<CappedStart> {
        let mut tx = self.repo.pool().begin().await?;
        SessionRepository::lock_owner_starts(&mut tx, session.owner).await?;
        let active = SessionRepository::count_active_remote(&mut tx, session.owner).await?;
        if active >= i64::from(limit) {
            return Ok(CappedStart::AtLimit { active });
        }
        let created = self.create_in_tx(&mut tx, session).await?;
        tx.commit().await?;
        Ok(if created {
            CappedStart::Created
        } else {
            CappedStart::Exists
        })
    }

    async fn create_in_tx(
        &self,
        tx: &mut PgConnection,
        session: NewSession<'_>,
    ) -> SessionsResult<bool> {
        let workspace = serde_json::to_value(session.workspace)?;
        let device_id = match session.provenance {
            SessionProvenance::Instance => None,
            SessionProvenance::Device { device_id } => Some(device_id),
        };
        let created = SessionRepository::insert_record(
            &mut *tx,
            NewSessionRecord {
                context_id: session.context_id,
                user_id: session.owner,
                agent: session.agent,
                mode: session.mode.as_str(),
                provenance: provenance_str(session.provenance),
                device_id,
                isolation: session.isolation.map(isolation_str),
                workspace: &workspace,
            },
        )
        .await?;
        if created && matches!(session.provenance, SessionProvenance::Instance) {
            let opened = custom_event(&SessionCustomEvent::SessionOpened(SessionOpenedPayload {
                mode: session.mode,
                provenance: session.provenance.clone(),
            }))?;
            let event = SessionEvent {
                seq: SessionCursor(0),
                turn: TurnIndex(0),
                event: opened,
            };
            self.record(tx, session.context_id, &[pending_event(&event)?])
                .await?;
        }
        Ok(created)
    }

    pub async fn owned(
        &self,
        owner: &UserId,
        context_id: &ContextId,
    ) -> SessionsResult<SessionOwner> {
        let row = self
            .repo
            .find_owned_session(context_id, owner)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        Ok(SessionOwner {
            owner: row.user_id.clone(),
            summary: summary_of(&row)?,
        })
    }

    pub async fn list(
        &self,
        owner: &UserId,
        query: &SessionListQuery,
    ) -> SessionsResult<SessionPage> {
        let limit = query
            .limit
            .unwrap_or(DEFAULT_LIST_LIMIT)
            .clamp(1, MAX_LIST_LIMIT);
        let after = query
            .cursor
            .as_deref()
            .map(|raw| {
                raw.parse::<KeysetCursor<String>>()
                    .map_err(SessionsError::MalformedCursor)
            })
            .transpose()?;
        let states: Vec<String> = query
            .states
            .iter()
            .map(|state| state_str(*state).to_owned())
            .collect();
        let modes: Vec<String> = query
            .modes
            .iter()
            .map(|mode| mode.as_str().to_owned())
            .collect();
        let mut rows = self
            .repo
            .list_owned_sessions(
                owner,
                ListFilter {
                    states: &states,
                    modes: &modes,
                    after: after.as_ref().map(|cursor| (cursor.at, cursor.id.as_str())),
                    limit: i64::from(limit) + 1,
                },
            )
            .await?;
        let page = usize::try_from(limit).unwrap_or(usize::MAX);
        let more = rows.len() > page;
        rows.truncate(page);
        let next_cursor = if more {
            rows.last().map(|row| {
                KeysetCursor::new(row.updated_at, row.context_id.as_str().to_owned()).to_string()
            })
        } else {
            None
        };
        let sessions = rows
            .iter()
            .map(summary_of)
            .collect::<SessionsResult<Vec<_>>>()?;
        Ok(SessionPage {
            sessions,
            next_cursor,
        })
    }

    pub async fn detail(
        &self,
        owner: &UserId,
        context_id: &ContextId,
    ) -> SessionsResult<SessionDetail> {
        let session = self.owned(owner, context_id).await?;
        let bounds = self.repo.find_snapshot_bounds(context_id).await?;
        let Some(max_seq) = bounds.max_seq else {
            return Ok(SessionDetail {
                summary: session.summary,
                messages: self.messages_snapshot(Vec::new(), SessionCursor(0), TurnIndex(0)),
                state: None,
                cursor: None,
            });
        };
        let through_open = bounds
            .earliest_open
            .map_or(max_seq, |open| (open - 1).min(max_seq));
        let snapshot = if through_open >= 0 {
            self.repo
                .find_state_snapshot(context_id, through_open)
                .await?
        } else {
            None
        };
        let first_delta = if through_open >= 0 {
            let after = snapshot.as_ref().map_or(-1, |s| s.seq);
            self.repo
                .find_first_state_delta(context_id, after, through_open)
                .await?
        } else {
            None
        };
        let through = first_delta.map_or(through_open, |delta| delta - 1);
        if through < 0 {
            return Ok(SessionDetail {
                summary: session.summary,
                messages: self.messages_snapshot(Vec::new(), SessionCursor(0), TurnIndex(0)),
                state: None,
                cursor: None,
            });
        }
        let completing: Vec<String> = COMPLETING.iter().map(|t| (*t).to_owned()).collect();
        let (completed, turn) = self
            .repo
            .count_completed_through(context_id, &completing, through)
            .await?;
        let parts = self.repo.list_client_parts(context_id, completed).await?;
        let cursor = cursor_of(through)?;
        let state = snapshot
            .map(|stored| -> SessionsResult<ClientEvent> {
                let raw = SessionEvent {
                    seq: cursor_of(stored.seq)?,
                    turn: turn_of(stored.turn),
                    event: serde_json::from_value(stored.event)?,
                };
                Ok(ClientSessionEvent::project(raw, &self.redaction).event)
            })
            .transpose()?;
        Ok(SessionDetail {
            summary: session.summary,
            messages: self.messages_snapshot(parts, cursor, turn_of(turn)),
            state,
            cursor: Some(cursor),
        })
    }

    // JSON: the transcript's client parts are AG-UI messages.
    fn messages_snapshot(
        &self,
        messages: Vec<serde_json::Value>,
        seq: SessionCursor,
        turn: TurnIndex,
    ) -> ClientEvent {
        let raw = SessionEvent {
            seq,
            turn,
            event: AgUiEvent::MessagesSnapshot {
                timestamp: Utc::now(),
                payload: MessagesSnapshotPayload { messages },
            },
        };
        ClientSessionEvent::project(raw, &self.redaction).event
    }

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

    async fn admit_device_event(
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
        let mut tx = self.repo.pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if locked.provenance != "instance" {
            return Err(SessionsError::DeviceReported(context_id.clone()));
        }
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
        let recorded = self.record(&mut tx, context_id, &pending).await?;
        tx.commit().await?;
        recorded.into_iter().map(cursor_of).collect()
    }

    pub(crate) async fn append_custom_in_tx(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        locked: &LockedRecord,
        custom: &SessionCustomEvent,
    ) -> SessionsResult<Option<SessionCursor>> {
        if locked.provenance != "instance" {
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

    async fn record(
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

    async fn derive_part(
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
        SessionRepository::insert_part(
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
        .await
    }

    pub async fn send_control(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        control: ClientControl,
    ) -> SessionsResult<ControlDelivery> {
        let mut tx = self.repo.pool().begin().await?;
        let locked = SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .filter(|locked| locked.user_id == *owner)
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        if locked.provenance == "instance" && self.runtime.is_none() {
            return Err(SessionsError::RuntimeUnavailable(context_id.clone()));
        }
        let routed = self
            .route_in_tx(
                &mut tx,
                context_id,
                &locked,
                DeviceControl::from(control),
                Some(owner),
            )
            .await?;
        tx.commit().await?;
        match routed {
            Routed::Queued(delivery) => Ok(delivery),
            Routed::Handoff(handoff) => {
                self.hand_off(handoff, true).await?;
                Ok(ControlDelivery::HandedToRuntime)
            },
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one transaction step over the locked session record: the connection, the record and the command are each a distinct input"
    )]
    pub(crate) async fn route_in_tx(
        &self,
        conn: &mut PgConnection,
        context_id: &ContextId,
        locked: &LockedRecord,
        command: DeviceControl,
        sent_by: Option<&UserId>,
    ) -> SessionsResult<Routed> {
        let Some(device_id) = locked.device_id.as_ref() else {
            return Ok(Routed::Handoff(Handoff {
                context_id: context_id.clone(),
                command,
                sent_by: sent_by.cloned(),
            }));
        };
        let kind = match &command {
            DeviceControl::Steer { .. } => "steer",
            DeviceControl::Cancel => "cancel",
            DeviceControl::Decided(_) => "decided",
        };
        let value = serde_json::to_value(&command)?;
        let expires_at = Utc::now() + CONTROL_TTL;
        let queued = SessionRepository::insert_control(
            conn,
            NewControl {
                device_id,
                context_id,
                kind,
                command: &value,
                sent_by,
                expires_at,
            },
        )
        .await?;
        Ok(Routed::Queued(ControlDelivery::Queued {
            seq: cursor_of(queued.seq)?.0,
            expires_at,
        }))
    }

    pub(crate) async fn hand_off(&self, handoff: Handoff, required: bool) -> SessionsResult<()> {
        let Some(runtime) = &self.runtime else {
            if required {
                return Err(SessionsError::RuntimeUnavailable(handoff.context_id));
            }
            tracing::debug!(
                context_id = %handoff.context_id,
                "no session runtime on this node; the decision is read from the approval store"
            );
            return Ok(());
        };
        match runtime
            .deliver(
                &handoff.context_id,
                handoff.command,
                handoff.sent_by.as_ref(),
            )
            .await
        {
            Ok(()) => Ok(()),
            Err(error) if required => Err(error.into()),
            Err(error) => {
                tracing::warn!(
                    context_id = %handoff.context_id,
                    %error,
                    "the session runtime did not take a recorded decision"
                );
                Ok(())
            },
        }
    }

    pub async fn update_state(
        &self,
        context_id: &ContextId,
        state: SessionState,
    ) -> SessionsResult<()> {
        let mut conn = self.repo.pool().acquire().await?;
        SessionRepository::update_state(&mut conn, context_id, state_str(state)).await?;
        if matches!(
            state,
            SessionState::Completed | SessionState::Cancelled | SessionState::Failed
        ) {
            SessionRepository::update_grants_expired(&mut conn, context_id).await?;
        }
        Ok(())
    }

    pub async fn tool_granted(&self, context_id: &ContextId, tool: &str) -> SessionsResult<bool> {
        self.repo.find_grant(context_id, tool).await
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Routed {
    Queued(ControlDelivery),
    Handoff(Handoff),
}
