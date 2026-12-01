//! The pure steps of the approval queue's state.
//!
//! A listed page replaces the pending list, except that the opened call the
//! list no longer holds (decided elsewhere, expired) is kept until it is
//! closed, replaced or decided here, and is read again by id. The recent
//! list is newest first by `decided_at`; two outcomes at one instant keep the
//! order they were recorded in. The phase is `Waiting` while a decision is in
//! flight, otherwise `Stale` while the last refresh failed over data already
//! shown, else `Content` or `Empty`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::CallId;
use systemprompt_models::sessions::{ApprovalOutcome, ApprovalView};

use super::{ApprovalsState, DecidedApproval, Recording};
use crate::client::core::Phase;

pub(super) fn merge(state: &mut ApprovalsState, listed: Vec<ApprovalView>) -> Option<CallId> {
    let held = std::mem::take(&mut state.pending);
    state.pending = listed
        .into_iter()
        .filter(|view| !state.deciding.contains(&view.call_id) && !is_decided(state, &view.call_id))
        .collect();
    let opened = state.opened.clone()?;
    if is_pending(state, &opened) || is_decided(state, &opened) {
        return None;
    }
    if let Some(view) = held.into_iter().find(|view| view.call_id == opened) {
        state.pending.push(view);
    }
    Some(opened)
}

pub(super) fn hold(state: &mut ApprovalsState, view: ApprovalView) {
    if is_decided(state, &view.call_id) {
        return;
    }
    match state
        .pending
        .iter_mut()
        .find(|held| held.call_id == view.call_id)
    {
        Some(held) => *held = view,
        None => state.pending.push(view),
    }
}

pub(super) fn record(state: &mut ApprovalsState, decided: DecidedApproval) {
    let at = state
        .decided
        .iter()
        .position(|done| done.decided_at < decided.decided_at)
        .unwrap_or(state.decided.len());
    state.decided.insert(at, decided);
}

pub(super) fn expire(state: &mut ApprovalsState, now: DateTime<Utc>) {
    let (expired, live): (Vec<_>, Vec<_>) = std::mem::take(&mut state.pending)
        .into_iter()
        .partition(|view| view.expires_at <= now && !state.deciding.contains(&view.call_id));
    state.pending = live;
    for view in expired {
        record(
            state,
            DecidedApproval {
                call_id: view.call_id.clone(),
                decided_at: view.expires_at,
                view: Some(view),
                recording: Recording::TimedOut,
                outcome: ApprovalOutcome::TimedOut,
                decided_by: None,
                decided_by_name: None,
            },
        );
    }
}

pub(super) fn phase(state: &ApprovalsState) -> Phase {
    if !state.deciding.is_empty() {
        return Phase::Waiting;
    }
    match (&state.refresh_fault, state.refreshed_at) {
        (Some(fault), Some(since)) => Phase::Stale {
            since,
            fault: fault.clone(),
        },
        (Some(fault), None) if state.pending.is_empty() && state.decided.is_empty() => {
            Phase::Error(fault.clone())
        },
        _ => Phase::loaded(!state.pending.is_empty() || !state.decided.is_empty()),
    }
}

pub(super) fn take(pending: &mut Vec<ApprovalView>, call_id: &CallId) -> Option<ApprovalView> {
    let index = pending.iter().position(|view| view.call_id == *call_id)?;
    Some(pending.remove(index))
}

fn is_pending(state: &ApprovalsState, call_id: &CallId) -> bool {
    state.pending.iter().any(|view| view.call_id == *call_id)
}

fn is_decided(state: &ApprovalsState, call_id: &CallId) -> bool {
    state.decided.iter().any(|done| done.call_id == *call_id)
}
