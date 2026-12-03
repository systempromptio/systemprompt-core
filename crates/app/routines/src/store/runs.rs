//! A run's life after the clock started it: its session recorded, its
//! question asked and answered, its end written with the retry its routine
//! plans, and the runs a closed app left going settled on the next start.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{TimeZone, Utc};

use super::{NewOp, RetryPending, RunPrompt, StoredRoutine, StoredRoutines, StoredRun, enqueue};
use crate::RoutinesError;
use crate::clock::MINUTE;
use crate::model::{
    RoutineConversation, RoutineFailure, RoutineInstructions, RoutineQuestion, RoutineRetry,
    RoutineRunState, RoutineRunTrigger, RunId,
};

pub const AGAIN: RoutineRetry = RoutineRetry {
    attempts: 2,
    minutes: 5,
};
pub const RESTART: &str = "restart";
pub const USER: &str = "user";
pub const FOLDER: &str = "folder";

/// How a run's session ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEnd {
    Finished,
    Failed(RoutineFailure),
    Cancelled,
}

fn run_mut<'a>(
    state: &'a mut StoredRoutines,
    run: &RunId,
) -> Result<&'a mut StoredRun, RoutinesError> {
    state
        .runs
        .iter_mut()
        .find(|stored| &stored.id == run)
        .ok_or_else(|| RoutinesError::UnknownRun {
            run: run.to_string(),
        })
}

fn report(state: &mut StoredRoutines, run: &RunId) -> Result<(), RoutinesError> {
    let routine = run_mut(state, run)?.routine.clone();
    let account = state
        .routine(&routine)
        .and_then(|stored| stored.account.clone());
    enqueue(
        state,
        NewOp::Run {
            routine,
            run: run.clone(),
        },
        account,
    );
    Ok(())
}

fn catch_up(since: i64, stored: &StoredRoutine) -> String {
    let at = Utc
        .timestamp_millis_opt(since)
        .single()
        .map_or_else(String::new, |at| {
            at.format("%A %-d %B %Y %H:%M UTC").to_string()
        });
    let zone = stored
        .definition
        .schedule
        .as_ref()
        .map_or_else(String::new, |schedule| format!(" ({})", schedule.timezone));
    format!(
        "This is a catch-up run: the app was closed or asleep when this scheduled task was due, so cover everything since {at}{zone}."
    )
}

pub fn run_prompt(stored: &StoredRoutine, since: Option<i64>) -> Option<RunPrompt> {
    let (text, skill) = match &stored.definition.instructions {
        RoutineInstructions::Prompt { text } => (text.clone(), None),
        RoutineInstructions::Skill { skill, text } => (
            text.clone()
                .unwrap_or_else(|| format!("Run the {skill} skill.")),
            Some(skill.clone()),
        ),
        RoutineInstructions::Agent { input, .. } => (input.clone(), None),
        RoutineInstructions::Command { .. } => return None,
    };
    let text = match since {
        Some(since) => format!("{}\n\n{text}", catch_up(since, stored)),
        None => text,
    };
    Some(RunPrompt { text, skill })
}

pub fn run_agent(stored: &StoredRoutine) -> Option<String> {
    match &stored.definition.instructions {
        RoutineInstructions::Agent { agent, .. } => Some(agent.clone()),
        _ => stored.definition.agent.clone(),
    }
}

pub fn begin_run(
    state: &mut StoredRoutines,
    run: &RunId,
    conversation: RoutineConversation,
    prompt: Option<RunPrompt>,
) -> Result<(), RoutinesError> {
    let stored = run_mut(state, run)?;
    stored.conversation = Some(conversation);
    stored.prompt = prompt;
    report(state, run)
}

pub fn ask_run(
    state: &mut StoredRoutines,
    run: &RunId,
    question: Option<RoutineQuestion>,
) -> Result<(), RoutinesError> {
    let stored = run_mut(state, run)?;
    stored.reason = question.as_ref().map(|_| "question".to_owned());
    stored.question = question;
    Ok(())
}

fn again(state: &mut StoredRoutines, run: &StoredRun) {
    if run.state != RoutineRunState::Failed
        || run.reason.as_deref() == Some(FOLDER)
        || run.trigger == RoutineRunTrigger::Manual
    {
        return;
    }
    let Some(stored) = state.routine_mut(&run.routine) else {
        return;
    };
    if !stored.definition.enabled {
        return;
    }
    let policy = stored.definition.retry.unwrap_or(AGAIN);
    let attempt = run.attempt.unwrap_or(0) + 1;
    if attempt > policy.attempts {
        return;
    }
    stored.retrying = Some(RetryPending {
        due: run.finished.unwrap_or_default() + i64::from(policy.minutes) * MINUTE,
        attempt,
        event: run.event.clone(),
    });
}

pub fn end_run(
    state: &mut StoredRoutines,
    run: &RunId,
    end: RunEnd,
    now: i64,
) -> Result<(), RoutinesError> {
    let stored = run_mut(state, run)?;
    if stored.state.finished() {
        return Ok(());
    }
    let (next, reason, failure) = match end {
        RunEnd::Finished => (RoutineRunState::Ok, None, None),
        RunEnd::Failed(failure) => (
            RoutineRunState::Failed,
            Some(failure.message.clone()),
            Some(failure),
        ),
        RunEnd::Cancelled => (RoutineRunState::Cancelled, Some(USER.to_owned()), None),
    };
    stored.state = next;
    stored.reason = reason;
    stored.failure = failure;
    stored.question = None;
    stored.prompt = None;
    stored.finished = Some(now);
    let ended = stored.clone();
    again(state, &ended);
    report(state, run)
}

pub fn settle_runs(
    state: &mut StoredRoutines,
    started_before: i64,
    now: i64,
    live: impl Fn(&StoredRun) -> bool,
) -> Result<Vec<RunId>, RoutinesError> {
    let cut: Vec<RunId> = state
        .runs
        .iter()
        .filter(|run| !run.state.finished())
        .filter(|run| run.started.is_none_or(|started| started < started_before))
        .filter(|run| !live(run))
        .map(|run| run.id.clone())
        .collect();
    for run in &cut {
        let failure = RoutineFailure {
            code: crate::model::RoutineFailureCode::Failed,
            message: RESTART.to_owned(),
            retryable: true,
            fields: None,
        };
        end_run(state, run, RunEnd::Failed(failure), now)?;
    }
    Ok(cut)
}

pub fn run_of_session<'a>(state: &'a StoredRoutines, session: &str) -> Option<&'a StoredRun> {
    state.runs.iter().find(|run| {
        matches!(&run.conversation, Some(RoutineConversation::Session { session: own, .. }) if own == session)
    })
}
