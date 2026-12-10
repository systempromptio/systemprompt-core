//! Messages: upserts, paged history and deletion, including a committed revert.
//! Reading the messages of a session that does not exist fails as not found.
//!
//! A rewrite of a message keeps the session and the creation time it was first
//! written with; the cost of a reply is not kept.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::store::change::Change;
use crate::store::error::{Result, dangling, not_found};
use crate::store::handle::Store;
use crate::store::id::{MessageId, SessionId, now_ms};
use crate::store::state::State;
use systemprompt_models::session::{Message, MessagePage, MessageWithParts};

impl Store {
    pub fn upsert_message(&self, message: &Message) -> Result<()> {
        self.write(|state, changes| {
            let stored = match state.messages.get(message.id()) {
                Some(existing) => kept(existing, message.clone()),
                None if state.sessions.contains_key(message.session_id()) => message.clone(),
                None => return Err(dangling("session", message.session_id())),
            };
            let inserted = state.set_message(without_cost(stored));
            changes.push(Change::MessageUpdated(message.clone()));
            if inserted && let Some(session) = state.sessions.get_mut(message.session_id()) {
                session.updated_at = now_ms();
                changes.push(Change::SessionUpdated(Box::new(session.clone())));
            }
            Ok(())
        })
    }

    pub fn get_message(&self, id: &MessageId) -> Result<Option<Message>> {
        self.read(|state| Ok(state.messages.get(id).cloned()))
    }

    pub fn messages(
        &self,
        session_id: &SessionId,
        page: &MessagePage,
    ) -> Result<Vec<MessageWithParts>> {
        self.read(|state| {
            let page = read_page(state, session_id, page);
            if page.is_empty() && !state.sessions.contains_key(session_id) {
                return Err(not_found("session", session_id));
            }
            Ok(page)
        })
    }

    pub fn delete_message(&self, id: &MessageId) -> Result<bool> {
        self.write(|state, changes| {
            let Some(message) = state.remove_message(id) else {
                return Ok(false);
            };
            changes.push(Change::MessageRemoved {
                session_id: message.session_id().clone(),
                message_id: id.clone(),
            });
            Ok(true)
        })
    }

    pub fn delete_messages_from(
        &self,
        session_id: &SessionId,
        from: &MessageId,
    ) -> Result<Vec<MessageId>> {
        self.write(|state, changes| {
            let removed: Vec<MessageId> = state
                .session_messages(session_id, None)
                .into_iter()
                .map(|message| message.id().clone())
                .filter(|id| id >= from)
                .collect();
            for message_id in &removed {
                state.remove_message(message_id);
                changes.push(Change::MessageRemoved {
                    session_id: session_id.clone(),
                    message_id: message_id.clone(),
                });
            }
            Ok(removed)
        })
    }
}

fn read_page(state: &State, session_id: &SessionId, page: &MessagePage) -> Vec<MessageWithParts> {
    let messages = state.session_messages(session_id, page.before.as_ref());
    let skip = page
        .limit
        .map_or(0, |limit| messages.len().saturating_sub(limit));
    messages
        .into_iter()
        .skip(skip)
        .map(|message| MessageWithParts {
            message: message.clone(),
            parts: state
                .message_parts(message.id())
                .into_iter()
                .filter(|part| &part.session_id == session_id)
                .cloned()
                .collect(),
        })
        .collect()
}

fn kept(existing: &Message, next: Message) -> Message {
    let (session_id, created_at) = (existing.session_id().clone(), existing.created_at());
    match next {
        Message::User(mut user) => {
            user.session_id = session_id;
            user.created_at = created_at;
            Message::User(user)
        },
        Message::Assistant(mut assistant) => {
            assistant.session_id = session_id;
            assistant.created_at = created_at;
            Message::Assistant(assistant)
        },
    }
}

fn without_cost(message: Message) -> Message {
    match message {
        Message::Assistant(mut assistant) => {
            assistant.usage.cost_microdollars = None;
            Message::Assistant(assistant)
        },
        user @ Message::User(_) => user,
    }
}
