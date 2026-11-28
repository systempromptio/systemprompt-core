//! The approval queue: the caller's pending held calls in the instance's
//! order, one idempotent decision per call, and the outcome the instance
//! recorded, whoever decided first.
//!
//! A decision is sent once: a second action on a call already being decided,
//! or already decided, sends nothing. What the instance answers is what the
//! state shows: a decision that met a call decided on another client shows
//! that client's recorded outcome, and one after the call's expiry shows the
//! timeout. A pending call whose expiry passes on the injected clock is
//! reported as timed out on the next [`ApprovalsAction::Tick`].
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::{CallId, UserId};
use systemprompt_models::bridge::manifest::PhoneFeature;
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalOutcome, ApprovalView, DecisionRecording,
};

use crate::client::core::{ClientContext, Fault, NotAdmitted, Phase, StateCell};

/// How the shown outcome came to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recording {
    /// This device's decision was the one recorded.
    Recorded,
    /// Another client decided first; the outcome is theirs.
    DecidedElsewhere,
    /// The decision arrived after the call expired.
    Expired,
    /// The call's expiry passed while it was pending here.
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecidedApproval {
    pub call_id: CallId,
    pub view: Option<ApprovalView>,
    pub recording: Recording,
    pub outcome: ApprovalOutcome,
    pub decided_by: Option<UserId>,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalsState {
    pub phase: Phase,
    /// Pending calls, in the order the instance listed them.
    pub pending: Vec<ApprovalView>,
    /// Calls decided while this machine ran, oldest first.
    pub decided: Vec<DecidedApproval>,
    /// Calls whose decision is in flight.
    pub deciding: Vec<CallId>,
    /// The last decision that failed to reach the instance, and why.
    pub decision_fault: Option<(CallId, Fault)>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalsAction {
    Refresh,
    /// Reads one call (opened from a notification) into the queue.
    Open(CallId),
    Decide {
        call_id: CallId,
        decision: ApprovalDecision,
    },
    /// Reports pending calls whose expiry has passed as timed out.
    Tick,
}

/// The approval queue. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Approvals {
    cell: StateCell<ApprovalsState>,
    context: ClientContext,
}

impl Approvals {
    pub fn new(context: &ClientContext) -> Result<Self, NotAdmitted> {
        context.require(PhoneFeature::Approvals)?;
        Ok(Self {
            cell: StateCell::new(ApprovalsState {
                phase: Phase::Loading,
                pending: Vec::new(),
                decided: Vec::new(),
                deciding: Vec::new(),
                decision_fault: None,
                refreshed_at: None,
            }),
            context: context.clone(),
        })
    }

    #[must_use]
    pub fn state(&self) -> ApprovalsState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<ApprovalsState> {
        &self.cell
    }

    pub async fn act(&self, action: ApprovalsAction) {
        match action {
            ApprovalsAction::Refresh => self.refresh().await,
            ApprovalsAction::Open(call_id) => self.open(&call_id).await,
            ApprovalsAction::Decide { call_id, decision } => self.decide(call_id, decision).await,
            ApprovalsAction::Tick => self.tick(),
        }
    }

    async fn refresh(&self) {
        match self.context.phone().pending_approvals().await {
            Ok(listed) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    state.pending = listed
                        .approvals
                        .into_iter()
                        .filter(|view| {
                            !state.deciding.contains(&view.call_id)
                                && !state.decided.iter().any(|done| done.call_id == view.call_id)
                        })
                        .collect();
                    state.refreshed_at = Some(now);
                    state.phase = Self::listing_phase(state);
                });
                self.tick();
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| {
                    state.phase = Phase::failed(fault, state.refreshed_at);
                });
            },
        }
    }

    async fn open(&self, call_id: &CallId) {
        match self.context.phone().read_approval(call_id).await {
            Ok(view) => self.cell.update(|state| {
                let known = state.pending.iter().any(|held| held.call_id == view.call_id)
                    || state.decided.iter().any(|done| done.call_id == view.call_id);
                if !known {
                    state.pending.push(view);
                }
                state.phase = Self::listing_phase(state);
            }),
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.decision_fault = Some((call_id.clone(), fault)));
            },
        }
    }

    async fn decide(&self, call_id: CallId, decision: ApprovalDecision) {
        let mut send = false;
        self.cell.update(|state| {
            let decided = state.decided.iter().any(|done| done.call_id == call_id);
            if !decided && !state.deciding.contains(&call_id) {
                state.deciding.push(call_id.clone());
                state.decision_fault = None;
                state.phase = Phase::Waiting;
                send = true;
            }
        });
        if !send {
            return;
        }
        let answer = self
            .context
            .phone()
            .decide_approval(&call_id, decision)
            .await;
        match answer {
            Ok(response) => self.cell.update(|state| {
                state.deciding.retain(|held| *held != call_id);
                let view = take(&mut state.pending, &call_id);
                state.decided.push(DecidedApproval {
                    call_id: response.call_id,
                    view,
                    recording: match response.recording {
                        DecisionRecording::Recorded => Recording::Recorded,
                        DecisionRecording::AlreadyDecided => Recording::DecidedElsewhere,
                        DecisionRecording::Expired => Recording::Expired,
                    },
                    outcome: response.outcome,
                    decided_by: response.decided_by,
                    decided_at: response.decided_at,
                });
                state.phase = Self::listing_phase(state);
            }),
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| {
                    state.deciding.retain(|held| *held != call_id);
                    state.decision_fault = Some((call_id.clone(), fault));
                    state.phase = Self::listing_phase(state);
                });
            },
        }
    }

    fn tick(&self) {
        let now = self.context.now();
        self.cell.update(|state| {
            let (expired, live): (Vec<_>, Vec<_>) = std::mem::take(&mut state.pending)
                .into_iter()
                .partition(|view| view.expires_at <= now && !state.deciding.contains(&view.call_id));
            state.pending = live;
            state
                .decided
                .extend(expired.into_iter().map(|view| DecidedApproval {
                    call_id: view.call_id.clone(),
                    decided_at: view.expires_at,
                    view: Some(view),
                    recording: Recording::TimedOut,
                    outcome: ApprovalOutcome::TimedOut,
                    decided_by: None,
                }));
            state.phase = Self::listing_phase(state);
        });
    }

    fn listing_phase(state: &ApprovalsState) -> Phase {
        if !state.deciding.is_empty() {
            Phase::Waiting
        } else {
            Phase::loaded(!state.pending.is_empty() || !state.decided.is_empty())
        }
    }
}

fn take(pending: &mut Vec<ApprovalView>, call_id: &CallId) -> Option<ApprovalView> {
    let index = pending.iter().position(|view| view.call_id == *call_id)?;
    Some(pending.remove(index))
}
