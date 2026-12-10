//! Parts and todo lists: part upserts, streamed text deltas and whole-list todo
//! replacement.
//!
//! A new part goes after the message's last one; a rewritten part keeps its
//! place, its message, its session and its creation time.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use crate::store::change::Change;
use crate::store::error::{Result, StoreError, dangling, not_found};
use crate::store::handle::Store;
use crate::store::id::{MessageId, PartId, SessionId, now_ms};
use crate::store::state::State;
use systemprompt_models::session::{Part, PartBody, Todo};

impl Store {
    pub fn upsert_part(&self, part: &Part) -> Result<Part> {
        self.write(|state, changes| {
            let stored = write_part(state, part.clone(), now_ms())?;
            changes.push(Change::PartUpdated(stored.clone()));
            Ok(stored)
        })
    }

    pub fn get_part(&self, id: &PartId) -> Result<Option<Part>> {
        self.read(|state| Ok(state.parts.get(id).map(|placed| placed.part.clone())))
    }

    pub fn parts(&self, message_id: &MessageId) -> Result<Vec<Part>> {
        self.read(|state| {
            Ok(state
                .message_parts(message_id)
                .into_iter()
                .cloned()
                .collect())
        })
    }

    pub fn append_text(&self, part_id: &PartId, delta: &str) -> Result<()> {
        if delta.is_empty() {
            return Ok(());
        }
        self.write(|state, changes| {
            let placed = state
                .parts
                .get_mut(part_id)
                .ok_or_else(|| not_found("part", part_id))?;
            let part = &mut placed.part;
            let (PartBody::Text { text, .. } | PartBody::Reasoning { text, .. }) = &mut part.body
            else {
                return Err(StoreError::NotText {
                    id: part_id.to_string(),
                });
            };
            text.push_str(delta);
            let len = text.len();
            part.updated_at = now_ms();
            changes.push(Change::PartDelta {
                session_id: part.session_id.clone(),
                message_id: part.message_id.clone(),
                part_id: part_id.clone(),
                delta: delta.to_owned(),
                len,
            });
            Ok(())
        })
    }

    pub fn delete_part(&self, id: &PartId) -> Result<bool> {
        self.write(|state, changes| {
            let Some(part) = state.remove_part(id) else {
                return Ok(false);
            };
            changes.push(Change::PartRemoved {
                session_id: part.session_id,
                message_id: part.message_id,
                part_id: part.id,
            });
            Ok(true)
        })
    }

    pub fn todos(&self, session_id: &SessionId) -> Result<Vec<Todo>> {
        self.read(|state| Ok(state.todos.get(session_id).cloned().unwrap_or_default()))
    }

    pub fn replace_todos(&self, session_id: &SessionId, todos: &[Todo]) -> Result<()> {
        self.write(|state, changes| {
            state.require_session(session_id)?;
            state.set_todos(session_id, todos.to_vec());
            changes.push(Change::TodosUpdated {
                session_id: session_id.clone(),
                todos: todos.to_vec(),
            });
            Ok(())
        })
    }
}

pub(super) fn write_part(state: &mut State, mut part: Part, updated_at: i64) -> Result<Part> {
    if let Some(existing) = state.parts.get(&part.id) {
        part.session_id = existing.part.session_id.clone();
        part.message_id = existing.part.message_id.clone();
        part.created_at = existing.part.created_at;
    } else if !state.messages.contains_key(&part.message_id) {
        return Err(dangling("message", &part.message_id));
    } else if !state.sessions.contains_key(&part.session_id) {
        return Err(dangling("session", &part.session_id));
    }
    part.updated_at = updated_at;
    Ok(state.put_part(part))
}
