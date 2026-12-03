//! [`Decisions`]: the signed-in person's own governance decisions, every
//! tool call the instance's govern hook decided for them, newest first.
//!
//! The list is read a page at a time and may be narrowed to one session by
//! the id the instance knows it by. A decision's detail is the row itself:
//! its tool, verdict, the policy and reason that decided it, and its trace.
//! The rules in force and each instance's sync line are not read from a
//! route: `client::screen::governance` builds them from the synced manifest
//! and the sync status.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use chrono::{DateTime, Utc};
use systemprompt_identifiers::NativeSessionId;
use systemprompt_models::bridge::governance_decisions::{
    DECISIONS_DEFAULT_LIMIT, GovernanceDecisionList, GovernanceDecisionQuery,
    GovernanceDecisionView,
};

use crate::client::core::{ClientContext, Fault, Phase, StateCell};

/// `exhausted` is set once a page came back short, so no older decision is
/// left to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionsState {
    pub phase: Phase,
    pub session: Option<NativeSessionId>,
    pub decisions: Vec<GovernanceDecisionView>,
    pub exhausted: bool,
    pub refreshed_at: Option<DateTime<Utc>>,
}

impl DecisionsState {
    #[must_use]
    pub fn decision(&self, id: &str) -> Option<&GovernanceDecisionView> {
        self.decisions.iter().find(|decision| decision.id == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionsAction {
    Refresh,
    Narrow(Option<NativeSessionId>),
    More,
}

#[derive(Debug, Clone)]
pub struct Decisions {
    cell: StateCell<DecisionsState>,
    context: ClientContext,
}

impl Decisions {
    #[must_use]
    pub fn new(context: &ClientContext) -> Self {
        Self {
            cell: StateCell::new(DecisionsState {
                phase: Phase::Loading,
                session: None,
                decisions: Vec::new(),
                exhausted: false,
                refreshed_at: None,
            }),
            context: context.clone(),
        }
    }

    #[must_use]
    pub fn state(&self) -> DecisionsState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<DecisionsState> {
        &self.cell
    }

    pub async fn act(&self, action: DecisionsAction) {
        if self.context.is_revoked() {
            return self
                .cell
                .update(|state| state.phase = Phase::Error(Fault::CredentialRefused));
        }
        match action {
            DecisionsAction::Refresh => self.load(None).await,
            DecisionsAction::Narrow(session) => {
                self.cell.update(|state| {
                    if state.session != session {
                        state.session = session;
                        state.decisions.clear();
                        state.exhausted = false;
                        state.refreshed_at = None;
                        state.phase = Phase::Loading;
                    }
                });
                self.load(None).await;
            },
            DecisionsAction::More => {
                let state = self.cell.get();
                let oldest = state.decisions.last().map(|decision| decision.decided_at);
                if let Some(before) = oldest.filter(|_instant| !state.exhausted) {
                    self.load(Some(before)).await;
                }
            },
        }
    }

    async fn load(&self, before: Option<DateTime<Utc>>) {
        let session = self.cell.get().session;
        let query = GovernanceDecisionQuery {
            session_id: session.clone(),
            limit: Some(DECISIONS_DEFAULT_LIMIT),
            before,
        };
        match self.context.phone().governance_decisions(&query).await {
            Ok(page) => {
                let now = self.context.now();
                self.cell.update(|state| {
                    if state.session == session {
                        keep(state, page, before.is_some());
                        state.refreshed_at = Some(now);
                        state.phase = Phase::loaded(!state.decisions.is_empty());
                    }
                });
            },
            Err(error) => {
                let fault = self.context.fault(&error);
                self.cell
                    .update(|state| state.phase = Phase::failed(fault, state.refreshed_at));
            },
        }
    }
}

fn keep(state: &mut DecisionsState, page: GovernanceDecisionList, older: bool) {
    let full = usize::try_from(DECISIONS_DEFAULT_LIMIT).unwrap_or(usize::MAX);
    state.exhausted = page.decisions.len() < full;
    if older {
        for decision in page.decisions {
            if state.decision(&decision.id).is_none() {
                state.decisions.push(decision);
            }
        }
    } else {
        state.decisions = page.decisions;
    }
}
