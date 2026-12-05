//! Where an owner message stands in its session's log, read from the log
//! alone: absent, taken (a `RUN_FINISHED` closes its turn or a later one, so
//! a role ran it), or waiting (recorded, and no role finished a turn with it:
//! its turn is in flight, or its launch failed before a role took it).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use sqlx::PgConnection;
use systemprompt_identifiers::{ContextId, MessageId, UserId};
use systemprompt_models::agui::{AgUiEvent, MessageRole};

use super::super::error::SessionsResult;
use super::super::repository::SessionRepository;
use super::super::transcript::TEXT_SOURCES;
use super::SessionService;

/// Where an owner message stands in its session's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageStanding {
    Absent,
    Taken,
    Waiting { text: String },
}

impl SessionService {
    pub async fn message_standing(
        &self,
        owner: &UserId,
        context_id: &ContextId,
        message_id: &MessageId,
    ) -> SessionsResult<MessageStanding> {
        self.owned(owner, context_id).await?;
        let mut conn = self.repo.pool().acquire().await?;
        let Some((turn, finished)) =
            SessionRepository::find_message_standing(&mut conn, context_id, message_id).await?
        else {
            return Ok(MessageStanding::Absent);
        };
        if finished {
            return Ok(MessageStanding::Taken);
        }
        let sources: Vec<String> = TEXT_SOURCES.iter().map(|t| (*t).to_owned()).collect();
        let events =
            SessionRepository::list_turn_events(&mut conn, context_id, turn, &sources).await?;
        let text = events
            .iter()
            .filter_map(|event| match event {
                AgUiEvent::TextMessageContent { payload, .. }
                    if payload.message_id == *message_id =>
                {
                    Some(payload.delta.as_str())
                },
                _ => None,
            })
            .collect();
        Ok(MessageStanding::Waiting { text })
    }

    pub(super) async fn without_held_messages(
        conn: &mut PgConnection,
        context_id: &ContextId,
        events: Vec<AgUiEvent>,
    ) -> SessionsResult<Vec<AgUiEvent>> {
        let asked: Vec<String> = events
            .iter()
            .filter_map(user_message_start)
            .map(|id| id.as_str().to_owned())
            .collect();
        if asked.is_empty() {
            return Ok(events);
        }
        let held = SessionRepository::list_user_message_ids(conn, context_id, &asked).await?;
        Ok(events
            .into_iter()
            .filter(|event| text_message_id(event).is_none_or(|id| !held.contains(id)))
            .collect())
    }
}

pub(super) fn user_message_start(event: &AgUiEvent) -> Option<&MessageId> {
    match event {
        AgUiEvent::TextMessageStart { payload, .. } if payload.role == MessageRole::User => {
            Some(&payload.message_id)
        },
        _ => None,
    }
}

fn text_message_id(event: &AgUiEvent) -> Option<&MessageId> {
    match event {
        AgUiEvent::TextMessageStart { payload, .. } => Some(&payload.message_id),
        AgUiEvent::TextMessageContent { payload, .. } => Some(&payload.message_id),
        AgUiEvent::TextMessageEnd { payload, .. } => Some(&payload.message_id),
        _ => None,
    }
}
