//! Sessions: creation, edits, listings, search and deletion of a whole subagent
//! tree.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::cmp::Reverse;

use crate::store::change::Change;
use crate::store::error::{Result, dangling};
use crate::store::handle::Store;
use crate::store::id::{ProjectId, SessionId, now_ms};
use crate::store::state::State;
use systemprompt_models::session::{DiffSummary, NewSession, RevertMarker, Session};

impl Store {
    pub fn create_session(&self, new: NewSession) -> Result<Session> {
        self.write(|state, changes| {
            ensure_owners(state, &new.project_id, new.parent_id.as_ref())?;
            let now = now_ms();
            let session = Session {
                id: SessionId::mint(self.ids()),
                project_id: new.project_id,
                parent_id: new.parent_id,
                directory: new.directory,
                title: new.title,
                agent: new.agent,
                model: new.model,
                permission: new.permission,
                revert: None,
                summary: DiffSummary::default(),
                metadata: new.metadata,
                created_at: now,
                updated_at: now,
                archived_at: None,
            };
            state.sessions.insert(session.id.clone(), session.clone());
            state.touch_project(&session.project_id, now);
            changes.push(Change::SessionCreated(Box::new(session.clone())));
            Ok(session)
        })
    }

    pub fn get_session(&self, id: &SessionId) -> Result<Option<Session>> {
        self.read(|state| Ok(state.sessions.get(id).cloned()))
    }

    pub fn update_session(
        &self,
        id: &SessionId,
        edit: impl FnOnce(&mut Session),
    ) -> Result<Session> {
        self.write(|state, changes| {
            let current = state.require_session(id)?.clone();
            let mut next = current.clone();
            edit(&mut next);
            let next = settle_edit(state, current, next);
            changes.push(Change::SessionUpdated(Box::new(next.clone())));
            Ok(next)
        })
    }

    pub fn set_title(&self, id: &SessionId, title: &str) -> Result<Session> {
        self.update_session(id, |session| title.clone_into(&mut session.title))
    }

    pub fn set_summary(&self, id: &SessionId, summary: DiffSummary) -> Result<Session> {
        self.update_session(id, |session| session.summary = summary)
    }

    pub fn set_archived(&self, id: &SessionId, archived: bool) -> Result<Session> {
        self.update_session(id, |session| {
            session.archived_at = if archived {
                Some(session.archived_at.unwrap_or_else(now_ms))
            } else {
                None
            };
        })
    }

    pub fn set_revert(&self, id: &SessionId, marker: RevertMarker) -> Result<Session> {
        self.update_session(id, |session| session.revert = Some(marker))
    }

    pub fn clear_revert(&self, id: &SessionId) -> Result<Session> {
        self.update_session(id, |session| session.revert = None)
    }

    pub fn root_sessions(
        &self,
        project_id: &ProjectId,
        include_archived: bool,
    ) -> Result<Vec<Session>> {
        self.read(|state| {
            let mut roots = state.sessions_where(|session| {
                &session.project_id == project_id
                    && session.parent_id.is_none()
                    && (include_archived || session.archived_at.is_none())
            });
            newest_first(&mut roots);
            Ok(roots)
        })
    }

    pub fn child_sessions(&self, parent_id: &SessionId) -> Result<Vec<Session>> {
        self.read(|state| {
            let mut children =
                state.sessions_where(|session| session.parent_id.as_ref() == Some(parent_id));
            children.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
            Ok(children)
        })
    }

    pub fn search_sessions(
        &self,
        project_id: Option<&ProjectId>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Session>> {
        let needle = query.trim().to_ascii_lowercase();
        self.read(|state| {
            let mut found = state.sessions_where(|session| {
                project_id.is_none_or(|project| &session.project_id == project)
                    && session.archived_at.is_none()
                    && session.title.to_ascii_lowercase().contains(&needle)
            });
            newest_first(&mut found);
            found.truncate(limit);
            Ok(found)
        })
    }

    pub fn delete_session(&self, id: &SessionId) -> Result<bool> {
        self.write(|state, changes| {
            let Some(root) = state.sessions.get(id).cloned() else {
                return Ok(false);
            };
            let tree = state.remove_tree(id);
            tracing::debug!(session = %id, removed = tree.len(), "session tree deleted");
            for (session_id, parent_id) in tree {
                changes.push(Change::SessionDeleted {
                    id: session_id,
                    project_id: root.project_id.clone(),
                    parent_id,
                });
            }
            Ok(true)
        })
    }
}

pub(super) fn ensure_owners(
    state: &State,
    project: &ProjectId,
    parent: Option<&SessionId>,
) -> Result<()> {
    if !state.projects.contains_key(project) {
        return Err(dangling("project", project));
    }
    match parent {
        Some(parent) if !state.sessions.contains_key(parent) => Err(dangling("session", parent)),
        _ => Ok(()),
    }
}

pub(super) fn settle_edit(state: &mut State, current: Session, mut next: Session) -> Session {
    next.id = current.id;
    next.project_id = current.project_id;
    next.parent_id = current.parent_id;
    next.created_at = current.created_at;
    next.updated_at = now_ms();
    state.sessions.insert(next.id.clone(), next.clone());
    next
}

fn newest_first(sessions: &mut [Session]) {
    sessions.sort_by(|a, b| {
        (Reverse(a.updated_at), Reverse(&a.id)).cmp(&(Reverse(b.updated_at), Reverse(&b.id)))
    });
}
