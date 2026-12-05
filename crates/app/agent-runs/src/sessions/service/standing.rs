//! Where an owner message stands in its session's log, read from the log
//! alone: absent, taken (a `RUN_FINISHED` closes its turn or a later one
//! without naming it among the steers the role left untaken, so a role ran
//! it), or waiting (recorded, and no role took it: its turn is in flight, its
//! launch failed before a role took it, or it was forwarded as a steer the
//! role ended its turn without taking). The messages waiting in a session are
//! what its next launch runs.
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

/// An owner message the log holds that no role has run, with its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingMessage {
    pub message_id: MessageId,
    pub text: String,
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
        let asked = [message_id.as_str().to_owned()];
        if SessionRepository::list_user_message_ids(&mut conn, context_id, &asked)
            .await?
            .is_empty()
        {
            return Ok(MessageStanding::Absent);
        }
        let waiting = Self::waiting_in(&mut conn, context_id).await?;
        Ok(waiting
            .into_iter()
            .find(|waiting| waiting.message_id == *message_id)
            .map_or(MessageStanding::Taken, |waiting| MessageStanding::Waiting {
                text: waiting.text,
            }))
    }

    pub async fn waiting_messages(
        &self,
        context_id: &ContextId,
    ) -> SessionsResult<Vec<WaitingMessage>> {
        let mut conn = self.repo.pool().acquire().await?;
        Self::waiting_in(&mut conn, context_id).await
    }

    async fn waiting_in(
        conn: &mut PgConnection,
        context_id: &ContextId,
    ) -> SessionsResult<Vec<WaitingMessage>> {
        let rows = SessionRepository::list_waiting_messages(conn, context_id).await?;
        let mut turns: Vec<i32> = rows.iter().map(|(_, turn)| *turn).collect();
        turns.dedup();
        let sources: Vec<String> = TEXT_SOURCES.iter().map(|t| (*t).to_owned()).collect();
        let mut events = Vec::new();
        for turn in turns {
            events.extend(
                SessionRepository::list_turn_events(conn, context_id, turn, &sources).await?,
            );
        }
        Ok(rows
            .into_iter()
            .map(|(message_id, _)| WaitingMessage {
                text: text_of(&events, &message_id),
                message_id,
            })
            .collect())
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

fn text_of(events: &[AgUiEvent], message_id: &MessageId) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            AgUiEvent::TextMessageContent { payload, .. } if payload.message_id == *message_id => {
                Some(payload.delta.as_str())
            },
            _ => None,
        })
        .collect()
}

const fn text_message_id(event: &AgUiEvent) -> Option<&MessageId> {
    match event {
        AgUiEvent::TextMessageStart { payload, .. } => Some(&payload.message_id),
        AgUiEvent::TextMessageContent { payload, .. } => Some(&payload.message_id),
        AgUiEvent::TextMessageEnd { payload, .. } => Some(&payload.message_id),
        _ => None,
    }
}
