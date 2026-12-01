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
//! A call opened by id (from a notification) stays shown across refreshes
//! until it is released, another is opened or it is decided: a refresh whose
//! list no longer holds it reads it again by id, so it is shown pending,
//! timed out once its expiry passes, or with the recorded outcome once
//! decided here; a call the instance no longer has is reported as that
//! read's fault. The recent list is newest first. A refresh that fails over
//! data already shown leaves the queue `Stale` with its fault until a
//! refresh succeeds; no other action clears it.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod listing;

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
    Recorded,
    DecidedElsewhere,
    Expired,
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecidedApproval {
    pub call_id: CallId,
    pub view: Option<ApprovalView>,
    pub recording: Recording,
    pub outcome: ApprovalOutcome,
    pub decided_by: Option<UserId>,
    pub decided_by_name: Option<String>,
    pub decided_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalsState {
    pub phase: Phase,
    pub pending: Vec<ApprovalView>,
    pub decided: Vec<DecidedApproval>,
    pub deciding: Vec<CallId>,
    pub opened: Option<CallId>,
    pub decision_fault: Option<(CallId, Fault)>,
    pub refresh_fault: Option<Fault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalsAction {
    Refresh,
    Open(CallId),
    ReleaseOpened,
    Decide {
        call_id: CallId,
        decision: ApprovalDecision,
    },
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
                opened: None,
                decision_fault: None,
                refresh_fault: None,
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
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            ApprovalsAction::Refresh => self.refresh().await,
            ApprovalsAction::Open(call_id) => self.open(call_id).await,
            ApprovalsAction::ReleaseOpened => self.cell.update(|state| state.opened = None),
            ApprovalsAction::Decide { call_id, decision } => self.decide(call_id, decision).await,
            ApprovalsAction::Tick => self.tick(),
        }
    }

    async fn refresh(&self) {
        match self.context.phone().pending_approvals().await {
            Ok(listed) => {
                let now = self.context.now();
                let mut reread = None;
                self.cell.update(|state| {
                    reread = listing::merge(state, listed.approvals);
                    state.refreshed_at = Some(now);
                    state.refresh_fault = None;
                    state.phase = listing::phase(state);
                });
                if let Some(call_id) = reread {
                    self.read(&call_id).await;
                }
                self.tick();
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| {
                    state.refresh_fault = Some(fault);
                    state.phase = listing::phase(state);
                });
            },
        }
    }

    async fn open(&self, call_id: CallId) {
        self.cell
            .update(|state| state.opened = Some(call_id.clone()));
        self.read(&call_id).await;
        self.tick();
    }

    async fn read(&self, call_id: &CallId) {
        match self.context.phone().read_approval(call_id).await {
            Ok(view) => self.cell.update(|state| {
                if state
                    .decision_fault
                    .as_ref()
                    .is_some_and(|(held, _)| held == call_id)
                {
                    state.decision_fault = None;
                }
                listing::hold(state, view);
                state.phase = listing::phase(state);
            }),
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.decision_fault = Some((call_id.clone(), fault)));
            },
        }
    }

    async fn decide(&self, call_id: CallId, decision: ApprovalDecision) {
        let mut shown = None;
        self.cell.update(|state| {
            let decided = state.decided.iter().any(|done| done.call_id == call_id);
            let held = state.pending.iter().find(|view| view.call_id == call_id);
            if let Some(view) = held.filter(|_| !decided && !state.deciding.contains(&call_id)) {
                shown = Some(view.clone());
                state.deciding.push(call_id.clone());
                state.decision_fault = None;
                state.phase = Phase::Waiting;
            }
        });
        let Some(shown) = shown else {
            return;
        };
        let answer = self.context.phone().decide_approval(&shown, decision).await;
        match answer {
            Ok(response) => self.cell.update(|state| {
                state.deciding.retain(|held| *held != call_id);
                let view = listing::take(&mut state.pending, &call_id);
                listing::record(
                    state,
                    DecidedApproval {
                        call_id: response.call_id,
                        view,
                        recording: match response.recording {
                            DecisionRecording::Recorded => Recording::Recorded,
                            DecisionRecording::AlreadyDecided => Recording::DecidedElsewhere,
                            DecisionRecording::Expired => Recording::Expired,
                        },
                        outcome: response.outcome,
                        decided_by: response.decided_by,
                        decided_by_name: response.decided_by_name,
                        decided_at: response.decided_at,
                    },
                );
                state.phase = listing::phase(state);
            }),
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell.update(|state| {
                    state.deciding.retain(|held| *held != call_id);
                    state.decision_fault = Some((call_id.clone(), fault));
                    state.phase = listing::phase(state);
                });
            },
        }
    }

    fn tick(&self) {
        let now = self.context.now();
        self.cell.update(|state| {
            listing::expire(state, now);
            state.phase = listing::phase(state);
        });
    }
}
