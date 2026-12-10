//! Forking: a new root session holding copies of a session's settled history
//! before a cut, with fresh ids in the same order. A reply that is still
//! running is left behind, and message ids named in the session's metadata
//! are renamed to their copies. The caller decides, under the same lock and
//! against every live root session, what of the source's metadata the fork
//! keeps and where it is placed.
//!
//! The same decision against live root sessions, under one lock, is offered
//! for creating a root session and for editing one, so a rule over several
//! sessions (the second-writer rule) cannot race another writer.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::HashMap;

use serde_json::Value;

use crate::store::change::Change;
use crate::store::error::{Result, not_found};
use crate::store::handle::Store;
use crate::store::handle::sessions::{ensure_owners, settle_edit};
use crate::store::id::{IdClock, MessageId, PartId, SessionId, now_ms};
use crate::store::state::State;
use systemprompt_models::session::{DiffSummary, JsonMap, Message, NewSession, Session};

type Decided<T, E> = std::result::Result<T, E>;

impl Store {
    pub fn fork_session(&self, id: &SessionId, before: Option<&MessageId>) -> Result<Session> {
        let forked =
            self.fork_session_with(id, before, |_, _| Ok::<(), std::convert::Infallible>(()))?;
        match forked {
            Ok((fork, ())) => Ok(fork),
            Err(never) => match never {},
        }
    }

    pub fn fork_session_with<T, E>(
        &self,
        id: &SessionId,
        before: Option<&MessageId>,
        decide: impl FnOnce(&mut Session, &[Session]) -> Decided<T, E>,
    ) -> Result<Decided<(Session, T), E>> {
        self.write(|state, changes| {
            let source = state.require_session(id)?.clone();
            if let Some(cut) = before {
                ensure_in_session(state, cut, id)?;
            }
            let live = state.live_roots();
            let now = now_ms();
            let mut fork = Session {
                id: SessionId::mint(self.ids()),
                parent_id: None,
                revert: None,
                summary: DiffSummary::default(),
                created_at: now,
                updated_at: now,
                archived_at: None,
                ..source
            };
            let decided = match decide(&mut fork, &live) {
                Ok(decided) => decided,
                Err(refused) => return Ok(Err(refused)),
            };
            ensure_owners(state, &fork.project_id, None)?;
            state.sessions.insert(fork.id.clone(), fork.clone());
            let renamed = copy_messages(state, self.ids(), id, before, &fork.id);
            let copied = renamed.len();
            for value in fork.metadata.values_mut() {
                rename_ids(value, &renamed);
            }
            state.sessions.insert(fork.id.clone(), fork.clone());
            state.touch_project(&fork.project_id, now);
            tracing::debug!(source = %id, fork = %fork.id, messages = copied, "session forked");
            changes.push(Change::SessionCreated(Box::new(fork.clone())));
            Ok(Ok((fork, decided)))
        })
    }

    pub fn create_root_session_with<T, E>(
        &self,
        new: NewSession,
        decide: impl FnOnce(&[Session]) -> Decided<(JsonMap, T), E>,
    ) -> Result<Decided<(Session, T), E>> {
        self.write(|state, changes| {
            let live = state.live_roots();
            let (metadata, decided) = match decide(&live) {
                Ok(decided) => decided,
                Err(refused) => return Ok(Err(refused)),
            };
            ensure_owners(state, &new.project_id, None)?;
            let now = now_ms();
            let session = Session {
                id: SessionId::mint(self.ids()),
                project_id: new.project_id,
                parent_id: None,
                directory: new.directory,
                title: new.title,
                agent: new.agent,
                model: new.model,
                permission: new.permission,
                revert: None,
                summary: DiffSummary::default(),
                metadata,
                created_at: now,
                updated_at: now,
                archived_at: None,
            };
            state.sessions.insert(session.id.clone(), session.clone());
            state.touch_project(&session.project_id, now);
            changes.push(Change::SessionCreated(Box::new(session.clone())));
            Ok(Ok((session, decided)))
        })
    }

    pub fn update_session_with<E>(
        &self,
        id: &SessionId,
        decide: impl FnOnce(&mut Session, &[Session]) -> Decided<bool, E>,
    ) -> Result<Decided<Session, E>> {
        self.write(|state, changes| {
            let current = state.require_session(id)?.clone();
            let live = state.live_roots();
            let mut next = current.clone();
            match decide(&mut next, &live) {
                Err(refused) => return Ok(Err(refused)),
                Ok(false) => return Ok(Ok(current)),
                Ok(true) => {},
            }
            let next = settle_edit(state, current, next);
            changes.push(Change::SessionUpdated(Box::new(next.clone())));
            Ok(Ok(next))
        })
    }
}

fn ensure_in_session(state: &State, message_id: &MessageId, session_id: &SessionId) -> Result<()> {
    match state.messages.get(message_id) {
        Some(message) if message.session_id() == session_id => Ok(()),
        _ => Err(not_found("message", message_id)),
    }
}

fn copy_messages(
    state: &mut State,
    ids: &IdClock,
    source: &SessionId,
    before: Option<&MessageId>,
    fork_id: &SessionId,
) -> HashMap<MessageId, MessageId> {
    let messages: Vec<Message> = state
        .session_messages(source, before)
        .into_iter()
        .filter(|message| !is_running(message))
        .cloned()
        .collect();
    let mut renamed: HashMap<MessageId, MessageId> = HashMap::with_capacity(messages.len());
    for message in messages {
        let old_id = message.id().clone();
        let new_id = MessageId::mint(ids);
        let copy = retarget(message, &new_id, fork_id, &renamed);
        state.set_message(copy);
        for (ordinal, mut part) in state.placed_parts(&old_id) {
            part.id = PartId::mint(ids);
            part.message_id = new_id.clone();
            part.session_id = fork_id.clone();
            state.place_part(part, ordinal);
        }
        renamed.insert(old_id, new_id);
    }
    renamed
}

fn is_running(message: &Message) -> bool {
    message
        .as_assistant()
        .is_some_and(|reply| reply.completed_at.is_none() && reply.error.is_none())
}

// JSON: session metadata is engine bookkeeping; any string in it that names a
// copied message is renamed to the copy.
fn rename_ids(value: &mut Value, renamed: &HashMap<MessageId, MessageId>) {
    match value {
        Value::String(text) => {
            if let Some(copy) = MessageId::parse(text).ok().and_then(|id| renamed.get(&id)) {
                *text = copy.to_string();
            }
        },
        Value::Array(items) => items.iter_mut().for_each(|item| rename_ids(item, renamed)),
        Value::Object(map) => map.values_mut().for_each(|item| rename_ids(item, renamed)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {},
    }
}

fn retarget(
    message: Message,
    new_id: &MessageId,
    fork_id: &SessionId,
    renamed: &HashMap<MessageId, MessageId>,
) -> Message {
    match message {
        Message::User(mut user) => {
            user.id = new_id.clone();
            user.session_id = fork_id.clone();
            Message::User(user)
        },
        Message::Assistant(mut assistant) => {
            assistant.id = new_id.clone();
            assistant.session_id = fork_id.clone();
            if let Some(parent) = renamed.get(&assistant.parent_id) {
                assistant.parent_id = parent.clone();
            }
            Message::Assistant(assistant)
        },
    }
}
