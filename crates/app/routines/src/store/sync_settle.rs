//! How Governance's answer to a sent outbox operation settles it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{ConflictBody, OutboxOp, RemoteRow, SyncPass};
use crate::model::RoutineId;

/// Governance's answer: its status and raw body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncAnswer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// What became of an operation: done, try it again now, or Governance stopped
/// answering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncSent {
    Done,
    Again,
    Offline,
}

const fn refused(status: u16) -> SyncSent {
    if matches!(status, 401 | 408 | 429) || status >= 500 {
        SyncSent::Offline
    } else {
        SyncSent::Done
    }
}

impl SyncPass<'_> {
    pub fn settle(&mut self, op: &OutboxOp, answer: Option<&SyncAnswer>) -> SyncSent {
        let Some(answer) = answer else {
            return SyncSent::Offline;
        };
        let sent = match op {
            OutboxOp::Put { .. } => self.settle_put(op, answer),
            OutboxOp::Delete { routine, .. } => self.settle_delete(routine, answer),
            OutboxOp::Run { .. } if answer.status == 200 => SyncSent::Done,
            OutboxOp::Run { .. } => refused(answer.status),
        };
        if sent == SyncSent::Done {
            self.finish(op);
        }
        sent
    }

    fn settle_put(&mut self, op: &OutboxOp, answer: &SyncAnswer) -> SyncSent {
        if answer.status == 200
            && let Ok(row) = serde_json::from_slice::<RemoteRow>(&answer.body)
        {
            self.written(&row);
            return SyncSent::Done;
        }
        if answer.status == 409 {
            return self.conflict(op, &answer.body);
        }
        let lost = self
            .state
            .routine(op.routine())
            .is_some_and(|stored| stored.revision.is_some());
        if answer.status == 404 && lost {
            if let Some(stored) = self.state.routine_mut(op.routine()) {
                stored.revision = None;
            }
            return SyncSent::Again;
        }
        refused(answer.status)
    }

    fn settle_delete(&mut self, routine: &RoutineId, answer: &SyncAnswer) -> SyncSent {
        if answer.status != 409 {
            return if answer.status == 200 {
                SyncSent::Done
            } else {
                refused(answer.status)
            };
        }
        let Ok(found) = serde_json::from_slice::<ConflictBody>(&answer.body) else {
            return SyncSent::Done;
        };
        if !found.current.deleted && &found.current.id == routine {
            self.adopt(&found.current, true, Some(self.now));
        }
        SyncSent::Done
    }

    fn written(&mut self, row: &RemoteRow) {
        let account = self.account.clone();
        if let Some(stored) = self.state.routine_mut(&row.id) {
            stored.revision = Some(row.revision);
            stored.owner = Some(row.owner());
            stored.account = Some(account);
        }
        for queued in self.state.outbox.iter_mut().flatten() {
            if let OutboxOp::Delete {
                routine, revision, ..
            } = queued
                && routine == &row.id
            {
                *revision = Some(row.revision);
            }
        }
    }

    fn conflict(&mut self, op: &OutboxOp, body: &[u8]) -> SyncSent {
        let Ok(found) = serde_json::from_slice::<ConflictBody>(body) else {
            return SyncSent::Done;
        };
        let current = found.current;
        let Some(stored) = self.state.routine(op.routine()).cloned() else {
            return SyncSent::Done;
        };
        let owner = stored
            .owner
            .clone()
            .flatten()
            .map_or_else(|| self.device.id.clone(), |owner| owner.device);
        let same = current.holds(&stored.definition);
        if !current.deleted && same && current.owner_device.as_deref() == Some(owner.as_str()) {
            self.written(&current);
            return SyncSent::Done;
        }
        let claimed = matches!(stored.owner, Some(None)) && same;
        self.adopt(&current, true, (!claimed).then_some(self.now));
        if let Some(outbox) = self.state.outbox.as_mut() {
            outbox.retain(|queued| {
                queued.id() == op.id() || queued.routine() != &current.id || queued.is_run()
            });
        }
        SyncSent::Done
    }
}
