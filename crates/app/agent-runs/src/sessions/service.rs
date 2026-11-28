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
use serde::de::DeserializeOwned;
use serde::de::IntoDeserializer;
use sqlx::PgConnection;
use systemprompt_identifiers::{AgentName, ContextId, DeviceId, UserId};
use systemprompt_models::agui::{
    AgUiEvent, CustomPayload, GenericCustomPayload, MessagesSnapshotPayload,
};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::sessions::{
    ClientControl, ClientEvent, ClientSessionEvent, DeviceControl, ExecutionMode, RemoteIsolation,
    SessionCursor, SessionCustomEvent, SessionDetail, SessionEvent, SessionListQuery,
    SessionOpenedPayload, SessionPage, SessionProvenance, SessionState, SessionSummary, TurnIndex,
    WorkspaceSource,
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

/// How many events one read of the log returns.
pub const SESSION_EVENT_PAGE: i64 = 500;
const DEFAULT_LIST_LIMIT: u32 = 50;
const MAX_LIST_LIMIT: u32 = 200;
/// How long a queued command waits for its device before it is not
/// delivered.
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

/// A session's record with the user who owns it.
#[derive(Debug, Clone)]
pub struct SessionOwner {
    pub owner: UserId,
    pub summary: SessionSummary,
}

/// Where a control command went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlDelivery {
    /// Queued for the session's device at `seq` of its queue.
    Queued { seq: u64, expires_at: DateTime<Utc> },
    /// Taken by the runtime running the session on the instance.
    HandedToRuntime,
}

/// A command for a session the instance runs, handed to the runtime after
/// the transaction that recorded it commits.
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
    T::deserialize(text).map_err(|_| SessionsError::Corrupt {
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
        agent: AgentName::new(row.agent_name.clone()),
        mode: parse_text("session_records.mode", &row.mode)?,
        provenance: provenance_of(&row.context_id, &row.provenance, row.device_id.as_ref())?,
        state: parse_text("session_records.state", &row.state)?,
        pending_approvals: u32::try_from(row.pending_approvals).unwrap_or(u32::MAX),
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn position(cursor: SessionCursor) -> SessionsResult<i64> {
    i64::try_from(cursor.0).map_err(|_| SessionsError::InvalidCursor(cursor.0.to_string()))
}

fn cursor_of(seq: i64) -> SessionsResult<SessionCursor> {
    u64::try_from(seq)
        .map(SessionCursor)
        .map_err(|_| SessionsError::Corrupt {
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

/// A session's typed custom event as the AG-UI `CUSTOM` event it travels as.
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
            turn: i32::try_from(event.turn.0).map_err(|_| SessionsError::Corrupt {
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

fn decode_events(values: Vec<serde_json::Value>) -> SessionsResult<Vec<AgUiEvent>> {
    values
        .into_iter()
        .map(|value| serde_json::from_value(value).map_err(SessionsError::from))
        .collect()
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

    /// Creates a session record; `false` when one with this id exists. A
    /// session the instance runs is opened with its `session_opened` event
    /// at seq 0; a device writes its own session's first event.
    pub async fn create(&self, session: NewSession<'_>) -> SessionsResult<bool> {
        let workspace = serde_json::to_value(session.workspace)?;
        let device_id = match session.provenance {
            SessionProvenance::Instance => None,
            SessionProvenance::Device { device_id } => Some(device_id),
        };
        let mut tx = self.repo.pool().begin().await?;
        let created = SessionRepository::insert_record(
            &mut tx,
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
            self.record(&mut tx, session.context_id, &[pending_event(&event)?])
                .await?;
        }
        tx.commit().await?;
        Ok(created)
    }

    /// The caller's session, or `SessionNotFound` when it is not theirs.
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
                    .map_err(|error| SessionsError::InvalidCursor(error.to_string()))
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

    /// What a client opens the caller's session with.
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

    /// The client view of the log after `after` (from the start when
    /// absent), at most `limit` events.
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

    /// Records events at the positions they carry. An event already recorded
    /// at its position is skipped; one that differs from the recorded event
    /// is refused with `SeqConflict` and nothing is written. Returns the
    /// positions this call recorded.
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
        let mut tx = self.repo.pool().begin().await?;
        SessionRepository::lock_record(&mut tx, context_id)
            .await?
            .ok_or_else(|| SessionsError::SessionNotFound(context_id.clone()))?;
        let recorded = self.record(&mut tx, context_id, &pending).await?;
        tx.commit().await?;
        recorded.into_iter().map(cursor_of).collect()
    }

    /// Records events of a session the instance runs after its last recorded
    /// event, in the given order, in `turn`.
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

    /// Appends one of the session's custom events after its last recorded
    /// event, in its latest turn, when the instance writes its log. A
    /// device-reported session's log is its device's: nothing is written
    /// and `None` is returned.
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
                seq: u64::try_from(*seq).unwrap_or_default(),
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
                let turn_events = decode_events(
                    SessionRepository::list_turn_events(conn, context_id, event.row.turn, &sources)
                        .await?,
                )?;
                text_part(&message_id, &turn_events)
            },
            Completion::ToolCall { tool_call_id } => {
                let sources: Vec<String> =
                    TOOL_CALL_SOURCES.iter().map(|t| (*t).to_owned()).collect();
                let turn_events = decode_events(
                    SessionRepository::list_turn_events(conn, context_id, event.row.turn, &sources)
                        .await?,
                )?;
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
                call_id: part.call_id.as_deref(),
                part: &raw,
                client_part: &client,
            },
        )
        .await
    }

    /// The owner's steering or cancel for a running session: queued for the
    /// session's device, or handed to the runtime running it.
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

    /// Addresses a command inside the caller's transaction: a queue row for
    /// a device session, or a handoff to run after commit for an instance
    /// session.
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
            seq: u64::try_from(queued.seq).unwrap_or_default(),
            expires_at,
        }))
    }

    /// Hands a committed command to the runtime. A decision reaches a
    /// runtime without it too, through the approval row its waiter reads, so
    /// only steering and cancel (`required`) fail when none is available.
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

    /// Moves the session to `state`, as its runtime reports it.
    pub async fn update_state(
        &self,
        context_id: &ContextId,
        state: SessionState,
    ) -> SessionsResult<()> {
        let mut conn = self.repo.pool().acquire().await?;
        SessionRepository::update_state(&mut conn, context_id, state_str(state)).await
    }

    /// Whether the owner granted `tool` for the rest of the session. A grant
    /// answers only a call the instance's verdict held for a person: a call
    /// policy denies is denied whatever is granted.
    pub async fn tool_granted(&self, context_id: &ContextId, tool: &str) -> SessionsResult<bool> {
        self.repo.find_grant(context_id, tool).await
    }
}

/// Where [`SessionService::route_in_tx`] addressed a command.
#[derive(Debug, Clone)]
pub(crate) enum Routed {
    Queued(ControlDelivery),
    Handoff(Handoff),
}
