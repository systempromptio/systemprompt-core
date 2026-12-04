//! Changes made on this device, each enqueued for Governance in the same write.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{DeviceOwner, NewOp, StoredRoutine, StoredRoutines, StoredRun, enqueue};
use crate::RoutinesError;
use crate::clock::ClockPlan;
use crate::model::{RoutineDefinition, RoutineId, RoutineRunTrigger, RunId, SyncAccountId};

/// A change the user makes to a local routine.
#[derive(Debug, Clone, PartialEq)]
pub enum LocalEdit {
    Create {
        id: RoutineId,
        definition: RoutineDefinition,
    },
    Update {
        id: RoutineId,
        definition: RoutineDefinition,
    },
    Pause {
        id: RoutineId,
    },
    Resume {
        id: RoutineId,
    },
    Remove {
        id: RoutineId,
    },
    MoveHere {
        id: RoutineId,
        owner: DeviceOwner,
    },
    Duplicate {
        from: RoutineId,
        id: RoutineId,
        name: String,
    },
}

fn touch<'a>(
    state: &'a mut StoredRoutines,
    id: &RoutineId,
    now: i64,
) -> Result<&'a mut StoredRoutine, RoutinesError> {
    let stored = state
        .routine_mut(id)
        .ok_or_else(|| RoutinesError::UnknownRoutine {
            routine: id.to_string(),
        })?;
    stored.updated = now;
    stored.reason = None;
    Ok(stored)
}

pub fn apply_edit(
    state: &mut StoredRoutines,
    edit: LocalEdit,
    now: i64,
    account: Option<SyncAccountId>,
) -> Result<(), RoutinesError> {
    let routine = match edit {
        LocalEdit::Create { id, definition } => {
            let mut stored = StoredRoutine::new(id.clone(), definition, now);
            stored.account.clone_from(&account);
            state.routines.push(stored);
            id
        },
        LocalEdit::Update { id, definition } => {
            let stored = touch(state, &id, now)?;
            stored.definition = definition;
            stored.conflict = None;
            id
        },
        LocalEdit::Pause { id } => {
            touch(state, &id, now)?.definition.enabled = false;
            id
        },
        LocalEdit::Resume { id } => {
            touch(state, &id, now)?.definition.enabled = true;
            id
        },
        LocalEdit::MoveHere { id, owner } => {
            touch(state, &id, now)?.owner = Some(Some(owner));
            id
        },
        LocalEdit::Duplicate { from, id, name } => {
            let mut definition = state
                .routine(&from)
                .ok_or_else(|| RoutinesError::UnknownRoutine {
                    routine: from.to_string(),
                })?
                .definition
                .clone();
            definition.name = name;
            let mut stored = StoredRoutine::new(id.clone(), definition, now);
            stored.account.clone_from(&account);
            state.routines.push(stored);
            id
        },
        LocalEdit::Remove { id } => {
            let revision = state
                .routine(&id)
                .ok_or_else(|| RoutinesError::UnknownRoutine {
                    routine: id.to_string(),
                })?
                .revision;
            state.routines.retain(|stored| stored.id != id);
            state.runs.retain(|run| run.routine != id);
            if let Some(events) = state.events.as_mut() {
                events.remove(&id);
            }
            enqueue(
                state,
                NewOp::Delete {
                    routine: id,
                    revision,
                },
                account,
            );
            return Ok(());
        },
    };
    enqueue(state, NewOp::Put { routine }, account);
    Ok(())
}

pub fn take_plan(
    state: &mut StoredRoutines,
    routine: &RoutineId,
    plan: &ClockPlan,
) -> Result<Vec<RunId>, RoutinesError> {
    let stored = state
        .routine_mut(routine)
        .ok_or_else(|| RoutinesError::UnknownRoutine {
            routine: routine.to_string(),
        })?;
    if let Some(due) = plan.due {
        stored.due = Some(due);
    }
    stored.retrying = None;
    let title = stored.definition.name.clone();
    let account = stored.account.clone();
    let mut made = Vec::new();
    for record in &plan.records {
        let id = RunId::try_new(format!("occ_{}", uuid::Uuid::new_v4().simple()))?;
        let trigger = if record.attempt.is_some() {
            RoutineRunTrigger::Retry
        } else {
            RoutineRunTrigger::Schedule
        };
        state.runs.insert(
            0,
            StoredRun {
                id: id.clone(),
                routine: routine.clone(),
                anchor: None,
                trigger,
                title: title.clone(),
                due: Some(record.due),
                event: None,
                attempt: record.attempt,
                started: None,
                state: record.state.run_state(),
                reason: Some(record.reason.as_str().to_owned()),
                finished: None,
                viewed: false,
                prompt: None,
                transcript: None,
                conversation: None,
                question: None,
                failure: None,
            },
        );
        enqueue(
            state,
            NewOp::Run {
                routine: routine.clone(),
                run: id.clone(),
            },
            account.clone(),
        );
        made.push(id);
    }
    Ok(made)
}
