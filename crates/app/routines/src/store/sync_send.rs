//! Sending the outbox: the request for each operation and how its answer
//! settles.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde::{Deserialize, Serialize};

use super::{ConflictBody, OutboxOp, ROUTINES_PATH, RemoteRow, SyncPass};
use crate::model::{DeviceId, RoutineDefinition, RoutineId, RoutineRunState, RunId};

/// The body of a routine write.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PutRoutineBody {
    pub owner_device: DeviceId,
    pub owner_name: String,
    pub definition: RoutineDefinition,
}

/// The body of a run summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PutRunBody {
    pub routine_id: RoutineId,
    pub device: DeviceId,
    pub state: RoutineRunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<String>,
}

/// The request one outbox operation makes.
#[derive(Debug, Clone, PartialEq)]
pub enum SyncRequest {
    PutRoutine {
        routine: RoutineId,
        if_match: Option<i64>,
        body: Box<PutRoutineBody>,
    },
    DeleteRoutine {
        routine: RoutineId,
        if_match: i64,
    },
    PutRun {
        run: RunId,
        body: PutRunBody,
    },
}

impl SyncRequest {
    pub const fn method(&self) -> &'static str {
        match self {
            Self::PutRoutine { .. } | Self::PutRun { .. } => "PUT",
            Self::DeleteRoutine { .. } => "DELETE",
        }
    }

    pub fn path(&self) -> String {
        match self {
            Self::PutRoutine { routine, .. } | Self::DeleteRoutine { routine, .. } => {
                format!("{ROUTINES_PATH}/routines/{routine}")
            },
            Self::PutRun { run, .. } => format!("{ROUTINES_PATH}/runs/{run}"),
        }
    }

    pub fn if_match(&self) -> Option<String> {
        match self {
            Self::PutRoutine { if_match, .. } => if_match.map(|revision| format!("\"{revision}\"")),
            Self::DeleteRoutine { if_match, .. } => Some(format!("\"{if_match}\"")),
            Self::PutRun { .. } => None,
        }
    }
}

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

fn millis_iso(ms: i64) -> Option<String> {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|at| at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

impl SyncPass<'_> {
    pub fn next_request(&mut self) -> Option<(OutboxOp, SyncRequest)> {
        loop {
            let op = self
                .state
                .outbox()
                .iter()
                .find(|op| op.belongs_to(&self.account))?
                .clone();
            match self.request_for(&op) {
                Some(request) => return Some((op, request)),
                None => self.finish(&op),
            }
        }
    }

    fn request_for(&self, op: &OutboxOp) -> Option<SyncRequest> {
        match op {
            OutboxOp::Put { id, routine, .. } => {
                let stored = self
                    .state
                    .routine(routine)
                    .filter(|stored| stored.belongs_to(&self.account))?;
                let later = self.state.outbox().iter().any(|queued| {
                    queued.id() != id && queued.routine() == routine && !queued.is_run()
                });
                if later {
                    return None;
                }
                let owner = stored.owner.clone().flatten();
                let name = owner
                    .as_ref()
                    .map_or(self.device.name.as_str(), |owner| owner.name.as_str());
                Some(SyncRequest::PutRoutine {
                    routine: routine.clone(),
                    if_match: stored.revision,
                    body: Box::new(PutRoutineBody {
                        owner_device: owner
                            .as_ref()
                            .map_or_else(|| self.device.id.clone(), |owner| owner.device.clone()),
                        owner_name: name.chars().take(128).collect(),
                        definition: stored.definition.clone(),
                    }),
                })
            },
            OutboxOp::Delete {
                routine, revision, ..
            } => Some(SyncRequest::DeleteRoutine {
                routine: routine.clone(),
                if_match: (*revision)?,
            }),
            OutboxOp::Run { routine, run, .. } => self.run_request(routine, run),
        }
    }

    fn run_request(&self, routine: &RoutineId, run: &RunId) -> Option<SyncRequest> {
        let record = self
            .state
            .runs
            .iter()
            .find(|candidate| &candidate.id == run)?;
        let stored = self
            .state
            .routine(routine)
            .filter(|stored| stored.belongs_to(&self.account))?;
        stored.revision?;
        if !stored.runs_on(&self.device.id) {
            return None;
        }
        let device = stored
            .owner
            .clone()
            .flatten()
            .map_or_else(|| self.device.id.clone(), |owner| owner.device);
        Some(SyncRequest::PutRun {
            run: run.clone(),
            body: PutRunBody {
                routine_id: routine.clone(),
                device,
                state: record.state,
                reason: record
                    .reason
                    .as_ref()
                    .map(|reason| reason.chars().take(500).collect()),
                started_at: record.started.and_then(millis_iso),
                ended_at: record.finished.and_then(millis_iso),
            },
        })
    }

    fn finish(&mut self, op: &OutboxOp) {
        if let Some(outbox) = self.state.outbox.as_mut() {
            outbox.retain(|queued| queued.id() != op.id());
        }
    }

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
