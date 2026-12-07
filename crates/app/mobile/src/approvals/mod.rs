//! The approvals slice: the caller's pending held calls in the instance's
//! order, one idempotent decision per call, and the outcome the instance
//! recorded, whoever decided first.
//!
//! A decision is sent once; a call decided on another client shows that
//! client's recorded outcome. [`Approvals::tick`] reports pending calls
//! whose expiry has passed as timed out. A call opened by id stays shown
//! across refreshes until [`Approvals::release_opened`], another open, or its
//! decision; `decided` is newest first.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod model;

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::approvals::{
    Approvals as Machine, ApprovalsAction, ApprovalsState,
};
use systemprompt_harness::client::core::features::APPROVALS;

use crate::app::App;
use crate::error::MobileError;
use crate::features::{self, FeatureFault, FeaturePhase, FeatureWatch};

// Why: a phone host draws and answers these, so it names them through this
// crate rather than depending on the harness and the models itself.
pub use systemprompt_harness::client::approvals::{DecidedApproval, Recording};
pub use systemprompt_identifiers::CallId;
pub use systemprompt_models::sessions::{
    AbsolutePath, ApprovalDecision, ApprovalOutcome, ApprovalSession, ApprovalView, HeldTarget,
    KindSwitch, NetworkDestination, PathAccess, PolicyWidening, ProposedApprovalDefault,
    SettingsProposal, TopicFollow,
};

/// The last decision that failed, and why.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DecisionFault {
    pub call_id: CallId,
    pub fault: FeatureFault,
}

/// The approval queue's state.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ApprovalsSnapshot {
    pub phase: FeaturePhase,
    pub pending: Vec<ApprovalView>,
    pub decided: Vec<DecidedApproval>,
    pub deciding: Vec<CallId>,
    pub opened: Option<CallId>,
    pub decision_fault: Option<DecisionFault>,
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// Told the approval queue's current state when registered, then every
/// state it reports, in order, each on a runtime worker thread.
#[uniffi::export(with_foreign)]
pub trait ApprovalsListener: Send + Sync {
    fn changed(&self, state: ApprovalsSnapshot);
}

/// The approvals slice of the signed-in session.
#[derive(Debug, uniffi::Object)]
pub struct Approvals {
    machine: Machine,
}

#[uniffi::export]
impl App {
    pub fn approvals(&self) -> Result<Arc<Approvals>, MobileError> {
        let (_signed_in, context) = features::admitted(self, APPROVALS)?;
        let machine = Machine::new(&context).map_err(features::not_admitted)?;
        Ok(Arc::new(Approvals { machine }))
    }
}

impl Approvals {
    fn act(&self, action: ApprovalsAction) -> impl Future<Output = Result<(), MobileError>> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await })
    }
}

#[uniffi::export]
impl Approvals {
    pub fn state(&self) -> ApprovalsSnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: Arc<dyn ApprovalsListener>,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, move |state| {
            listener.changed(state);
        })
        .await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(ApprovalsAction::Refresh).await
    }

    pub async fn open(&self, call_id: CallId) -> Result<(), MobileError> {
        self.act(ApprovalsAction::Open(call_id)).await
    }

    pub async fn release_opened(&self) -> Result<(), MobileError> {
        self.act(ApprovalsAction::ReleaseOpened).await
    }

    pub async fn decide(
        &self,
        call_id: CallId,
        decision: ApprovalDecision,
    ) -> Result<(), MobileError> {
        self.act(ApprovalsAction::Decide { call_id, decision })
            .await
    }

    pub async fn tick(&self) -> Result<(), MobileError> {
        self.act(ApprovalsAction::Tick).await
    }
}

fn snapshot(state: &ApprovalsState) -> ApprovalsSnapshot {
    ApprovalsSnapshot {
        phase: features::phase(&state.phase),
        pending: state.pending.clone(),
        decided: state.decided.clone(),
        deciding: state.deciding.clone(),
        opened: state.opened.clone(),
        decision_fault: state
            .decision_fault
            .as_ref()
            .map(|(call_id, fault)| DecisionFault {
                call_id: call_id.clone(),
                fault: features::fault(fault),
            }),
        refreshed_at: state.refreshed_at,
    }
}
