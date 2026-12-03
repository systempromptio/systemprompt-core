//! Changing the brain: governing the open fact, entering a fact, editing
//! the open fact's fields, erasing it, and deciding a proposal.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::{Map, Value};
use systemprompt_identifiers::{BrainFactId, BrainProposalId};
use systemprompt_models::brain::EnteredFact;

use super::{Brain, WriteOutcome};
use crate::client::screen::brain::{Decision, FactAction};

impl Brain {
    pub(super) async fn govern(&self, action: FactAction, reason: &str) {
        let mut target = None;
        self.cell.update(|state| {
            if let Some(detail) = state.detail.as_mut()
                && action.accepts(reason)
                && detail.begin(action)
            {
                target = Some(detail.id.clone());
            }
        });
        let Some(id) = target else {
            return;
        };
        let phone = self.context.phone();
        let sent = match action {
            FactAction::Confirm => phone.confirm_fact(&id).await.map(|_revision| ()),
            FactAction::Pin => phone.pin_fact(&id).await.map(|_revision| ()),
            FactAction::Unpin => phone.unpin_fact(&id).await.map(|_revision| ()),
            FactAction::Retract => phone.retract_fact(&id, reason).await.map(|_revision| ()),
            FactAction::Dispute => phone.dispute_fact(&id, reason).await.map(|_dispute| ()),
        };
        let result = sent.map_err(|error| self.failure(&error));
        let done = result.is_ok();
        self.cell.update(|state| {
            if let Some(detail) = state.detail.as_mut().filter(|detail| detail.id == id) {
                detail.finish(action, result);
            }
        });
        if done {
            self.read(&id).await;
            self.load(false).await;
        }
    }

    pub(super) async fn enter(&self, fact: &EnteredFact) {
        let outcome = match self.context.phone().enter_fact(fact).await {
            Ok(outbox) => WriteOutcome::Entered(outbox),
            Err(error) => WriteOutcome::Failed(self.failure(&error)),
        };
        self.cell.update(|state| state.write = Some(outcome));
        self.load(false).await;
    }

    // JSON: a fact's fields, shaped by its kind's declaration on the instance.
    pub(super) async fn edit(&self, fields: Map<String, Value>) {
        let Some(id) = self.open_fact() else {
            return;
        };
        let outcome = match self.context.phone().edit_fact_fields(&id, fields).await {
            Ok(_revision) => WriteOutcome::Edited(id.clone()),
            Err(error) => WriteOutcome::Failed(self.failure(&error)),
        };
        self.cell.update(|state| state.write = Some(outcome));
        self.read(&id).await;
        self.load(false).await;
    }

    pub(super) async fn erase(&self) {
        let Some(id) = self.open_fact() else {
            return;
        };
        let outcome = match self.context.phone().erase_fact(&id).await {
            Ok(()) => WriteOutcome::Erased(id.clone()),
            Err(error) => WriteOutcome::Failed(self.failure(&error)),
        };
        let erased = matches!(outcome, WriteOutcome::Erased(_));
        self.cell.update(|state| {
            state.write = Some(outcome);
            if erased && state.detail.as_ref().is_some_and(|detail| detail.id == id) {
                state.detail = None;
                state.listing.selected = None;
            }
        });
        self.load(false).await;
    }

    pub(super) async fn decide(&self, proposal: &BrainProposalId, decision: Decision) {
        let mut begun = false;
        self.cell
            .update(|state| begun = state.proposals.begin(proposal, decision));
        if !begun {
            return;
        }
        let phone = self.context.phone();
        let sent = match decision {
            Decision::Approve => phone.approve_brain_proposal(proposal).await,
            Decision::Reject => phone.reject_brain_proposal(proposal).await,
        };
        let result = sent.map_err(|error| self.failure(&error));
        self.cell
            .update(|state| state.proposals.finish(proposal, result));
        self.load_proposals().await;
    }

    fn open_fact(&self) -> Option<BrainFactId> {
        self.cell.get().detail.map(|detail| detail.id)
    }
}
