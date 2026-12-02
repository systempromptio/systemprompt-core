//! One sync pass over the local store: read the feed, upload, claim.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{
    ChangesPage, DeviceOwner, NewOp, RemoteRow, StoredRoutine, StoredRoutines, SyncCursor, enqueue,
};
use crate::model::{DeviceId, RoutineId, SyncAccountId};

/// This device, as the sync names it: its relay peer id and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncDevice {
    pub id: DeviceId,
    pub name: String,
}

/// A sync pass of one account on one device over the local store.
#[derive(Debug)]
pub struct SyncPass<'a> {
    pub state: &'a mut StoredRoutines,
    pub account: SyncAccountId,
    pub device: SyncDevice,
    pub now: i64,
}

impl SyncPass<'_> {
    pub fn since(&self) -> Option<&str> {
        self.state
            .sync
            .as_ref()
            .filter(|kept| kept.account == self.account)
            .map(|kept| kept.cursor.as_str())
    }

    pub fn cursor_refused(&mut self) {
        self.state.sync = None;
    }

    pub fn apply_page(&mut self, page: &ChangesPage) -> Vec<RoutineId> {
        let waiting: Vec<RoutineId> = self
            .state
            .outbox()
            .iter()
            .filter(|op| !op.is_run() && op.belongs_to(&self.account))
            .map(|op| op.routine().clone())
            .collect();
        let touched = page
            .routines
            .iter()
            .filter(|row| !waiting.contains(&row.id))
            .filter(|row| self.adopt(row, false, None))
            .map(|row| row.id.clone())
            .collect();
        self.state.sync = Some(SyncCursor {
            account: self.account.clone(),
            cursor: page.cursor.clone(),
        });
        touched
    }

    pub fn adopt(&mut self, row: &RemoteRow, force: bool, conflict: Option<i64>) -> bool {
        let index = self
            .state
            .routines
            .iter()
            .position(|stored| stored.id == row.id);
        let current = index.map(|at| &self.state.routines[at]);
        if current.is_some_and(|stored| !stored.belongs_to(&self.account)) {
            return false;
        }
        if row.deleted {
            let Some(at) = index else { return false };
            self.state.routines.remove(at);
            self.state.runs.retain(|run| run.routine != row.id);
            return true;
        }
        let newer = current
            .and_then(|stored| stored.revision)
            .is_none_or(|revision| revision < row.revision);
        if !force && !newer {
            return false;
        }
        let Some(definition) = row.decoded() else {
            return false;
        };
        let mut next = current
            .cloned()
            .unwrap_or_else(|| StoredRoutine::new(row.id.clone(), definition.clone(), self.now));
        next.definition = definition;
        next.revision = Some(row.revision);
        next.owner = Some(row.owner());
        next.account = Some(self.account.clone());
        next.updated = row.updated_ms().unwrap_or(self.now);
        next.conflict = conflict;
        match index {
            Some(at) => self.state.routines[at] = next,
            None => self.state.routines.push(next),
        }
        true
    }

    pub fn prepare(&mut self) {
        let queued = |state: &StoredRoutines, id: &RoutineId| {
            state
                .outbox()
                .iter()
                .any(|op| matches!(op, super::OutboxOp::Put { routine, .. } if routine == id))
        };
        let missing: Vec<RoutineId> = self
            .state
            .routines
            .iter()
            .filter(|stored| stored.belongs_to(&self.account) && stored.revision.is_none())
            .filter(|stored| !queued(self.state, &stored.id))
            .map(|stored| stored.id.clone())
            .collect();
        for id in missing {
            self.upload(&id);
        }
        let unclaimed: Vec<(RoutineId, Option<SyncAccountId>)> = self
            .state
            .routines
            .iter()
            .filter(|stored| stored.belongs_to(&self.account) && matches!(stored.owner, Some(None)))
            .filter(|stored| !queued(self.state, &stored.id))
            .map(|stored| (stored.id.clone(), stored.account.clone()))
            .collect();
        for (routine, account) in unclaimed {
            enqueue(self.state, NewOp::Put { routine }, account);
        }
    }

    fn upload(&mut self, id: &RoutineId) {
        let owner = DeviceOwner {
            device: self.device.id.clone(),
            name: self.device.name.clone(),
        };
        let account = Some(self.account.clone());
        if let Some(stored) = self.state.routine_mut(id) {
            if stored.owner.is_none() {
                stored.owner = Some(Some(owner));
            }
            stored.account.clone_from(&account);
        }
        for op in self.state.outbox.iter_mut().flatten() {
            if op.routine() == id && op.account().is_none() {
                op.account_mut().clone_from(&account);
            }
        }
        enqueue(
            self.state,
            NewOp::Put {
                routine: id.clone(),
            },
            account,
        );
    }

    pub fn here(&self, routine: &RoutineId) -> bool {
        self.state
            .routine(routine)
            .is_some_and(|stored| stored.runs_on(&self.device.id))
    }
}
