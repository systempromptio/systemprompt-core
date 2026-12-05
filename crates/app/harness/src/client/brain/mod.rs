//! [`Brain`]: the organisation's facts and the proposals awaiting a decision,
//! as one signed-in person reads and governs them.
//!
//! The state is the brain screen's own models (`systemprompt_screens::brain`):
//! the filtered, paged [`FactListing`], the open fact's [`FactDetail`] with
//! its timeline and why-view, and the [`ProposalInbox`]. A desktop builds the
//! same models from its brain service, so one set of views draws both. A
//! failure is a [`BrainFailure`]; a brain the instance has not enabled is
//! `BrainFailure::Disabled`. No feature of the phone member policy names the
//! brain: the instance decides each call. Only an admin may list proposals:
//! once the instance refuses the listing, the inbox reads empty and later
//! refreshes no longer ask.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod facts;
mod failure;
mod writes;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::{Map, Value};
use systemprompt_client::PhoneError;
use systemprompt_identifiers::{BrainFactId, BrainProposalId, EventOutboxId};
use systemprompt_models::brain::EnteredFact;

pub use failure::failure_of;

use crate::client::core::{ClientContext, Fault, StateCell};
use crate::client::screen::brain::{
    BrainFailure, Decision, FactAction, FactDetail, FactFilter, FactListing, ProposalInbox,
};

/// What the last entry, field edit or erasure did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteOutcome {
    Entered(EventOutboxId),
    Edited(BrainFactId),
    Erased(BrainFactId),
    Failed(BrainFailure),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrainState {
    pub listing: FactListing,
    pub detail: Option<FactDetail>,
    pub proposals: ProposalInbox,
    pub write: Option<WriteOutcome>,
}

/// One thing a person does to the brain. `Fact`, `EditFields` and `Erase`
/// act on the open fact; a `reason` is read by `Dispute` and `Retract`.
#[derive(Debug, Clone)]
pub enum BrainAction {
    Refresh,
    Filter(FactFilter),
    More,
    Open(BrainFactId),
    Close,
    Fact {
        action: FactAction,
        reason: String,
    },
    Enter(EnteredFact),
    // JSON: fact fields are typed by the fact's kind declaration, which only the
    // instance holds.
    EditFields(Map<String, Value>),
    Erase,
    Decide {
        proposal: BrainProposalId,
        decision: Decision,
    },
}

#[derive(Debug, Clone)]
pub struct Brain {
    cell: StateCell<BrainState>,
    context: ClientContext,
    proposals_refused: Arc<AtomicBool>,
}

impl Brain {
    #[must_use]
    pub fn new(context: &ClientContext) -> Self {
        Self {
            cell: StateCell::new(BrainState::default()),
            context: context.clone(),
            proposals_refused: Arc::new(AtomicBool::new(false)),
        }
    }

    #[must_use]
    pub fn state(&self) -> BrainState {
        self.cell.get()
    }

    #[must_use]
    pub const fn cell(&self) -> &StateCell<BrainState> {
        &self.cell
    }

    pub async fn act(&self, action: BrainAction) {
        match action {
            BrainAction::Refresh => {
                self.load(false).await;
                self.load_proposals().await;
            },
            BrainAction::Filter(filter) => {
                let mut changed = false;
                self.cell
                    .update(|state| changed = state.listing.set_filter(filter));
                if changed {
                    self.load(false).await;
                }
            },
            BrainAction::More => self.load(true).await,
            BrainAction::Open(id) => self.open(id).await,
            BrainAction::Close => self.cell.update(|state| state.detail = None),
            BrainAction::Fact { action, reason } => self.govern(action, &reason).await,
            BrainAction::Enter(fact) => self.enter(&fact).await,
            BrainAction::EditFields(fields) => self.edit(fields).await,
            BrainAction::Erase => self.erase().await,
            BrainAction::Decide { proposal, decision } => self.decide(&proposal, decision).await,
        }
    }

    fn failure(&self, error: &PhoneError) -> BrainFailure {
        if self.context.fault(error) == Fault::CredentialRefused {
            return BrainFailure::SignedOut;
        }
        failure_of(error)
    }
}
