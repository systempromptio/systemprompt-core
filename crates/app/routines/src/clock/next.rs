//! When a routine runs next, and the occurrences it has not taken.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{LIMIT, ZonedCron};
use crate::model::RoutineDefinition;
use crate::store::StoredRoutine;

fn cron_of(definition: &RoutineDefinition) -> Option<ZonedCron> {
    if !definition.enabled {
        return None;
    }
    ZonedCron::from_schedule(definition.schedule.as_ref()?).ok()
}

pub fn next_run(definition: &RoutineDefinition, now: i64) -> Option<i64> {
    if let Some(once) = definition.once {
        return (definition.enabled && once.at > now).then_some(once.at);
    }
    cron_of(definition)?.next_after(now)
}

pub fn occurrences(definition: &RoutineDefinition, after: i64, until: i64) -> Vec<i64> {
    if let Some(once) = definition.once {
        let runs = definition.enabled && once.at > after && once.at <= until;
        return if runs { vec![once.at] } else { Vec::new() };
    }
    let Some(cron) = cron_of(definition) else {
        return Vec::new();
    };
    if until <= after {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut cursor = until.saturating_add(1);
    while found.len() < LIMIT {
        match cron.previous_before(cursor) {
            Some(previous) if previous > after => {
                found.push(previous);
                cursor = previous;
            },
            _ => break,
        }
    }
    found.reverse();
    found
}

pub fn floor(stored: &StoredRoutine) -> i64 {
    stored.due.unwrap_or(0).max(stored.updated)
}

pub fn finished(stored: &StoredRoutine) -> bool {
    stored
        .definition
        .once
        .is_some_and(|once| once.at <= floor(stored))
}

pub fn oldest(stored: &StoredRoutine) -> i64 {
    if let Some(once) = stored.definition.once {
        return once.at;
    }
    let start = floor(stored);
    stored
        .definition
        .schedule
        .as_ref()
        .and_then(|schedule| ZonedCron::from_schedule(schedule).ok())
        .and_then(|cron| cron.next_after(start))
        .unwrap_or(start)
}
