//! The order of an instance's projects, set by drag or by a step.
//!
//! The saved order lists project ids; a project shown for the first time is
//! appended, a project no longer shown keeps its place, and `arrange` sorts
//! the shown projects by it (saved ones first, the rest after in the order
//! shown). A move that changes nothing reports `false`, so nothing is saved.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_device::protocol::ids::AccountId;
use systemprompt_identifiers::engine::ProjectId;

use super::ledger::{InstanceLedger, ListStep};

/// Where a dragged project lands beside its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectPlace {
    Before,
    After,
}

#[must_use]
pub fn with_shown(saved: &[ProjectId], shown: &[ProjectId]) -> Vec<ProjectId> {
    let mut order = saved.to_vec();
    for project in shown {
        if !order.contains(project) {
            order.push(project.clone());
        }
    }
    order
}

#[must_use]
pub fn moved(
    order: &[ProjectId],
    project: &ProjectId,
    target: &ProjectId,
    place: ProjectPlace,
) -> Option<Vec<ProjectId>> {
    if project == target || !order.contains(project) || !order.contains(target) {
        return None;
    }
    let mut next: Vec<ProjectId> = order.iter().filter(|id| *id != project).cloned().collect();
    let at = next.iter().position(|id| id == target)? + usize::from(place == ProjectPlace::After);
    next.insert(at, project.clone());
    (next != order).then_some(next)
}

#[must_use]
pub fn stepped(
    order: &[ProjectId],
    shown: &[ProjectId],
    project: &ProjectId,
    step: ListStep,
) -> Option<Vec<ProjectId>> {
    let index = shown.iter().position(|id| id == project)?;
    let (neighbour, place) = match step {
        ListStep::Up => (shown.get(index.checked_sub(1)?)?, ProjectPlace::Before),
        ListStep::Down => (shown.get(index + 1)?, ProjectPlace::After),
    };
    moved(order, project, neighbour, place)
}

#[must_use]
pub fn arrange(order: &[ProjectId], shown: &[ProjectId]) -> Vec<ProjectId> {
    let mut arranged: Vec<ProjectId> = order
        .iter()
        .filter(|id| shown.contains(id))
        .cloned()
        .collect();
    arranged.extend(shown.iter().filter(|id| !order.contains(id)).cloned());
    arranged
}

impl InstanceLedger {
    #[must_use]
    pub fn project_order(&self, account: &AccountId) -> &[ProjectId] {
        self.entry(account)
            .map(|entry| entry.projects.as_slice())
            .unwrap_or_default()
    }

    pub fn note_projects(&mut self, account: &AccountId, shown: &[ProjectId]) -> bool {
        let next = with_shown(self.project_order(account), shown);
        self.replace_projects(account, next)
    }

    pub fn move_project(
        &mut self,
        account: &AccountId,
        project: &ProjectId,
        target: &ProjectId,
        place: ProjectPlace,
    ) -> bool {
        moved(self.project_order(account), project, target, place)
            .is_some_and(|next| self.replace_projects(account, next))
    }

    pub fn step_project(
        &mut self,
        account: &AccountId,
        shown: &[ProjectId],
        project: &ProjectId,
        step: ListStep,
    ) -> bool {
        let order = with_shown(self.project_order(account), shown);
        stepped(&order, shown, project, step)
            .is_some_and(|next| self.replace_projects(account, next))
    }

    fn replace_projects(&mut self, account: &AccountId, next: Vec<ProjectId>) -> bool {
        if self.project_order(account) == next.as_slice() {
            return false;
        }
        self.entry_mut(account).projects = next;
        true
    }
}
