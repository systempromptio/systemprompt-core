//! Projects: one per worktree, created on first use.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::cmp::Reverse;
use std::path::Path;

use crate::store::change::Change;
use crate::store::error::{Result, not_found};
use crate::store::handle::Store;
use crate::store::id::{ProjectId, now_ms};
use systemprompt_models::session::Project;

impl Store {
    pub fn ensure_project(&self, worktree: &Path, name: &str) -> Result<Project> {
        let key = worktree.to_string_lossy().into_owned();
        self.write(|state, changes| {
            if let Some(existing) = state
                .projects
                .values()
                .find(|project| project.worktree.to_string_lossy() == key)
            {
                return Ok(existing.clone());
            }
            let now = now_ms();
            let project = Project {
                id: ProjectId::mint(self.ids()),
                worktree: worktree.to_path_buf(),
                name: name.to_owned(),
                created_at: now,
                updated_at: now,
            };
            state.projects.insert(project.id.clone(), project.clone());
            changes.push(Change::ProjectUpdated(project.clone()));
            Ok(project)
        })
    }

    pub fn get_project(&self, id: &ProjectId) -> Result<Option<Project>> {
        self.read(|state| Ok(state.projects.get(id).cloned()))
    }

    pub fn list_projects(&self) -> Result<Vec<Project>> {
        self.read(|state| {
            let mut projects: Vec<Project> = state.projects.values().cloned().collect();
            projects.sort_by(|a, b| {
                (Reverse(a.updated_at), Reverse(&a.id))
                    .cmp(&(Reverse(b.updated_at), Reverse(&b.id)))
            });
            Ok(projects)
        })
    }

    pub fn rename_project(&self, id: &ProjectId, name: &str) -> Result<Project> {
        self.write(|state, changes| {
            let project = state
                .projects
                .get_mut(id)
                .ok_or_else(|| not_found("project", id))?;
            name.clone_into(&mut project.name);
            project.updated_at = now_ms();
            let project = project.clone();
            changes.push(Change::ProjectUpdated(project.clone()));
            Ok(project)
        })
    }

    pub fn delete_project(&self, id: &ProjectId) -> Result<bool> {
        self.write(|state, changes| {
            let Some(sessions) = state.remove_project(id) else {
                return Ok(false);
            };
            for (session_id, parent_id) in sessions {
                changes.push(Change::SessionDeleted {
                    id: session_id,
                    project_id: id.clone(),
                    parent_id,
                });
            }
            changes.push(Change::ProjectDeleted { id: id.clone() });
            tracing::debug!(project = %id, "project deleted");
            Ok(true)
        })
    }
}
