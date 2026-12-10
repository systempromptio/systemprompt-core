//! The working copy the store keeps in memory: every row in ordered maps, with
//! two indexes (the messages of a session, the parts of a message in their
//! order). The record of the instance is the durable copy; this one is rebuilt
//! from it.
//!
//! Removal cascades the way the rows depend on each other: a session takes its
//! messages, parts, todos and artifacts with it, a message its parts, and an
//! artifact that named a removed message keeps no message.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod content;

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::store::error::{Result, not_found};
use crate::store::id::{MessageId, PartId, ProjectId, SessionId};
use systemprompt_models::session::{Artifact, Message, Part, Project, Session, Todo};

pub(crate) type Tree = Vec<(SessionId, Option<SessionId>)>;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) projects: BTreeMap<ProjectId, Project>,
    pub(crate) sessions: BTreeMap<SessionId, Session>,
    pub(crate) messages: BTreeMap<MessageId, Message>,
    pub(crate) by_session: BTreeMap<SessionId, BTreeSet<MessageId>>,
    pub(crate) parts: BTreeMap<PartId, Placed>,
    pub(crate) by_message: BTreeMap<MessageId, BTreeSet<(u64, PartId)>>,
    pub(crate) todos: BTreeMap<SessionId, Vec<Todo>>,
    pub(crate) artifacts: Vec<Artifact>,
    pub(crate) index_only: BTreeSet<SessionId>,
}

pub(crate) struct Placed {
    pub(crate) ordinal: u64,
    pub(crate) part: Part,
}

impl State {
    pub(crate) fn require_session(&self, id: &SessionId) -> Result<&Session> {
        self.sessions
            .get(id)
            .ok_or_else(|| not_found("session", id))
    }

    pub(crate) fn sessions_where(&self, keep: impl Fn(&Session) -> bool) -> Vec<Session> {
        self.sessions
            .values()
            .filter(|session| keep(session))
            .cloned()
            .collect()
    }

    pub(crate) fn live_roots(&self) -> Vec<Session> {
        let mut live = self
            .sessions_where(|session| session.parent_id.is_none() && session.archived_at.is_none());
        live.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        live
    }

    pub(crate) fn touch_project(&mut self, id: &ProjectId, now: i64) {
        if let Some(project) = self.projects.get_mut(id) {
            project.updated_at = now;
        }
    }

    pub(crate) fn session_tree(&self, id: &SessionId) -> Tree {
        let Some(root) = self.sessions.get(id) else {
            return Vec::new();
        };
        let mut found = vec![(0usize, root.id.clone(), root.parent_id.clone())];
        let mut next = 0;
        while let Some((depth, parent, _)) = found.get(next).cloned() {
            next += 1;
            for child in self
                .sessions
                .values()
                .filter(|session| session.parent_id.as_ref() == Some(&parent))
            {
                if found.iter().all(|(_, seen, _)| seen != &child.id) {
                    found.push((depth + 1, child.id.clone(), child.parent_id.clone()));
                }
            }
        }
        found.sort_by(|a, b| (Reverse(a.0), &a.1).cmp(&(Reverse(b.0), &b.1)));
        found
            .into_iter()
            .map(|(_, session, parent)| (session, parent))
            .collect()
    }

    pub(crate) fn remove_session(&mut self, id: &SessionId) -> Option<Session> {
        self.forget_contents(id);
        self.index_only.remove(id);
        self.sessions.remove(id)
    }

    pub(crate) fn remove_tree(&mut self, id: &SessionId) -> Tree {
        let tree = self.session_tree(id);
        for (session, _) in &tree {
            self.remove_session(session);
        }
        tree
    }

    pub(crate) fn forget_lineage(&mut self, root: &SessionId) {
        for (session, _) in self.session_tree(root) {
            if &session != root {
                self.remove_session(&session);
            }
        }
        self.forget_contents(root);
    }

    pub(crate) fn forget_contents(&mut self, id: &SessionId) {
        for message in self.by_session.remove(id).unwrap_or_default() {
            self.remove_message(&message);
        }
        let strays: Vec<PartId> = self
            .parts
            .iter()
            .filter(|(_, placed)| &placed.part.session_id == id)
            .map(|(part, _)| part.clone())
            .collect();
        for part in strays {
            self.remove_part(&part);
        }
        self.todos.remove(id);
        self.artifacts.retain(|artifact| &artifact.session_id != id);
    }

    pub(crate) fn remove_project(&mut self, id: &ProjectId) -> Option<Tree> {
        self.projects.remove(id)?;
        let mut owned: Vec<&Session> = self
            .sessions
            .values()
            .filter(|session| &session.project_id == id)
            .collect();
        owned.sort_by(|a, b| {
            (&a.parent_id, a.updated_at, a.created_at, &a.id).cmp(&(
                &b.parent_id,
                b.updated_at,
                b.created_at,
                &b.id,
            ))
        });
        let tree: Tree = owned
            .into_iter()
            .map(|session| (session.id.clone(), session.parent_id.clone()))
            .collect();
        for (session, _) in &tree {
            self.remove_session(session);
        }
        Some(tree)
    }
}
