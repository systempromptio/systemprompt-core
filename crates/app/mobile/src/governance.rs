//! The governance slice: the signed-in person's own governance decisions
//! ([`Governance`]), newest first, a page at a time, narrowed to a session on
//! request.
//!
//! A Rust host drives it; nothing here crosses the generated binding. A
//! decision's detail is its row ([`GovernanceSnapshot::decision`]). The live
//! sync line is the session's own `SyncState`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use systemprompt_harness::client::governance::{Decisions, DecisionsAction, DecisionsState};
use systemprompt_identifiers::NativeSessionId;
use systemprompt_models::bridge::governance_decisions::GovernanceDecisionView;

use crate::app::App;
use crate::error::MobileError;
use crate::features::{self, FeaturePhase, FeatureWatch};

/// The decisions list's state. `exhausted` is set once no older decision is
/// left to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GovernanceSnapshot {
    pub phase: FeaturePhase,
    pub session: Option<NativeSessionId>,
    pub decisions: Vec<GovernanceDecisionView>,
    pub exhausted: bool,
    pub refreshed_at: Option<DateTime<Utc>>,
}

impl GovernanceSnapshot {
    #[must_use]
    pub fn decision(&self, id: &str) -> Option<&GovernanceDecisionView> {
        self.decisions.iter().find(|decision| decision.id == id)
    }
}

/// The governance decisions of the signed-in person.
#[derive(Debug)]
pub struct Governance {
    machine: Decisions,
}

impl App {
    pub fn governance(&self) -> Result<Arc<Governance>, MobileError> {
        let context = self.signed_in()?.context()?;
        Ok(Arc::new(Governance {
            machine: Decisions::new(features::live(&context)?),
        }))
    }
}

impl Governance {
    #[must_use]
    pub fn state(&self) -> GovernanceSnapshot {
        snapshot(&self.machine.state())
    }

    pub async fn watch(
        &self,
        listener: impl Fn(GovernanceSnapshot) + Send + Sync + 'static,
    ) -> Result<Arc<FeatureWatch>, MobileError> {
        features::watch(self.machine.cell().clone(), snapshot, listener).await
    }

    pub async fn refresh(&self) -> Result<(), MobileError> {
        self.act(DecisionsAction::Refresh).await
    }

    pub async fn narrow(&self, session: Option<NativeSessionId>) -> Result<(), MobileError> {
        self.act(DecisionsAction::Narrow(session)).await
    }

    pub async fn more(&self) -> Result<(), MobileError> {
        self.act(DecisionsAction::More).await
    }

    async fn act(&self, action: DecisionsAction) -> Result<(), MobileError> {
        let machine = self.machine.clone();
        features::perform(async move { machine.act(action).await }).await
    }
}

fn snapshot(state: &DecisionsState) -> GovernanceSnapshot {
    GovernanceSnapshot {
        phase: features::phase(&state.phase),
        session: state.session.clone(),
        decisions: state.decisions.clone(),
        exhausted: state.exhausted,
        refreshed_at: state.refreshed_at,
    }
}
