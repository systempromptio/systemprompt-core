//! Messages, parts, todos and artifacts inside the working copy, with the
//! indexes kept in step.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeSet;

use crate::store::id::{MessageId, PartId, SessionId};
use crate::store::state::{Placed, State};
use systemprompt_models::session::{Artifact, ArtifactId, Message, Part, Todo};

impl State {
    pub(crate) fn set_message(&mut self, message: Message) -> bool {
        let id = message.id().clone();
        let previous = self.messages.insert(id.clone(), message);
        if let Some(previous) = &previous
            && let Some(ids) = self.by_session.get_mut(previous.session_id())
        {
            ids.remove(&id);
        }
        if let Some(message) = self.messages.get(&id) {
            self.by_session
                .entry(message.session_id().clone())
                .or_default()
                .insert(id);
        }
        previous.is_none()
    }

    pub(crate) fn remove_message(&mut self, id: &MessageId) -> Option<Message> {
        let message = self.messages.remove(id)?;
        if let Some(ids) = self.by_session.get_mut(message.session_id()) {
            ids.remove(id);
        }
        for (_, part) in self.by_message.remove(id).unwrap_or_default() {
            self.parts.remove(&part);
        }
        for artifact in &mut self.artifacts {
            if artifact.message_id.as_ref() == Some(id) {
                artifact.message_id = None;
            }
        }
        Some(message)
    }

    pub(crate) fn session_messages(
        &self,
        session: &SessionId,
        before: Option<&MessageId>,
    ) -> Vec<&Message> {
        self.by_session
            .get(session)
            .into_iter()
            .flatten()
            .filter(|id| before.is_none_or(|cut| *id < cut))
            .filter_map(|id| self.messages.get(id))
            .collect()
    }

    pub(crate) fn message_parts(&self, message: &MessageId) -> Vec<&Part> {
        self.by_message
            .get(message)
            .into_iter()
            .flatten()
            .filter_map(|(_, id)| self.parts.get(id))
            .map(|placed| &placed.part)
            .collect()
    }

    pub(crate) fn put_part(&mut self, part: Part) -> Part {
        let ordinal = self.parts.get(&part.id).map_or_else(
            || {
                self.by_message
                    .get(&part.message_id)
                    .and_then(BTreeSet::last)
                    .map_or(0, |(last, _)| last.saturating_add(1))
            },
            |placed| placed.ordinal,
        );
        self.place_part(part.clone(), ordinal);
        part
    }

    pub(crate) fn place_part(&mut self, part: Part, ordinal: u64) {
        self.remove_part(&part.id);
        self.by_message
            .entry(part.message_id.clone())
            .or_default()
            .insert((ordinal, part.id.clone()));
        self.parts.insert(part.id.clone(), Placed { ordinal, part });
    }

    pub(crate) fn remove_part(&mut self, id: &PartId) -> Option<Part> {
        let placed = self.parts.remove(id)?;
        if let Some(order) = self.by_message.get_mut(&placed.part.message_id) {
            order.remove(&(placed.ordinal, id.clone()));
        }
        Some(placed.part)
    }

    pub(crate) fn placed_parts(&self, message: &MessageId) -> Vec<(u64, Part)> {
        self.by_message
            .get(message)
            .into_iter()
            .flatten()
            .filter_map(|(ordinal, id)| {
                self.parts
                    .get(id)
                    .map(|placed| (*ordinal, placed.part.clone()))
            })
            .collect()
    }

    pub(crate) fn set_todos(&mut self, session: &SessionId, todos: Vec<Todo>) {
        if todos.is_empty() {
            self.todos.remove(session);
        } else {
            self.todos.insert(session.clone(), todos);
        }
    }

    pub(crate) fn artifact(&self, id: &ArtifactId) -> Option<&Artifact> {
        self.artifacts.iter().find(|artifact| &artifact.id == id)
    }

    pub(crate) fn put_artifact(&mut self, artifact: Artifact) {
        match self
            .artifacts
            .iter_mut()
            .find(|held| held.id == artifact.id)
        {
            Some(held) => *held = artifact,
            None => self.artifacts.push(artifact),
        }
    }

    pub(crate) fn remove_artifact(&mut self, id: &ArtifactId) -> Option<Artifact> {
        let index = self
            .artifacts
            .iter()
            .position(|artifact| &artifact.id == id)?;
        Some(self.artifacts.remove(index))
    }
}
