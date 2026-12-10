//! Reading sessions: a page of the owner's sessions and one session's detail
//! with the snapshot its stream resumes from, each message marked with what
//! the log recorded of it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::Utc;
use systemprompt_identifiers::{ContextId, UserId};
use systemprompt_models::agui::{AgUiEvent, MessagesSnapshotPayload};
use systemprompt_models::api::KeysetCursor;
use systemprompt_models::sessions::{
    ClientEvent, ClientSessionEvent, SessionCursor, SessionDetail, SessionEvent, SessionListQuery,
    SessionOrigin, SessionPage, TurnIndex,
};

use super::super::error::{SessionsError, SessionsResult};
use super::super::repository::records::ListFilter;
use super::super::transcript::COMPLETING;
use super::convert::{cursor_of, state_str, summary_of, turn_of};
use super::{DEFAULT_LIST_LIMIT, MAX_LIST_LIMIT, SessionService};

impl SessionService {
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
                    archived: query.archived,
                    after: after.as_ref().map(|cursor| (cursor.at, cursor.id.as_str())),
                    limit: i64::from(limit) + 1,
                    schedule: query.schedule.as_ref(),
                    origin: query.origin.map(SessionOrigin::as_str),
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
                references: Vec::new(),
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
                references: Vec::new(),
            });
        }
        let completing: Vec<String> = COMPLETING.iter().map(|t| (*t).to_owned()).collect();
        let (completed, turn) = self
            .repo
            .count_completed_through(context_id, &completing, through)
            .await?;
        let mut parts = self.repo.list_client_parts(context_id, completed).await?;
        self.mark_parts(context_id, through, &mut parts).await?;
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
        let references = self.references_through(context_id, through).await?;
        Ok(SessionDetail {
            summary: session.summary,
            messages: self.messages_snapshot(parts, cursor, turn_of(turn)),
            state,
            cursor: Some(cursor),
            references,
        })
    }

    // JSON: the transcript's client parts are AG-UI messages.
    pub(super) fn messages_snapshot(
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
}
