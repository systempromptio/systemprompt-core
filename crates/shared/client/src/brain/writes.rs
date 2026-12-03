//! Changing the brain: entering a fact, governing one (confirm, pin, unpin,
//! dispute, retract, erase, field edits) and deciding a proposal.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use serde_json::{Map, Value};
use systemprompt_identifiers::{BrainDisputeId, BrainFactId, BrainProposalId, EventOutboxId};
use systemprompt_models::ApiPaths;
use systemprompt_models::brain::client::{
    DisputeCreated, DisputeRequest, EnterAccepted, FieldsRequest, RetractRequest,
};
use systemprompt_models::brain::{EnteredFact, FactRevision};

use super::ACTION;
use crate::phone::{PhoneClient, PhoneResult};

const PROPOSAL_ID: &str = "proposal_id";
const CONFIRM: &str = "confirm";
const PIN: &str = "pin";
const UNPIN: &str = "unpin";
const DISPUTE: &str = "dispute";
const RETRACT: &str = "retract";
const ERASE: &str = "erase";
const FIELDS: &str = "fields";
const APPROVE: &str = "approve";
const REJECT: &str = "reject";

impl PhoneClient {
    pub async fn enter_fact(&self, fact: &EnteredFact) -> PhoneResult<EventOutboxId> {
        let url = self.url(ApiPaths::BRAIN_FACTS, &[])?;
        let accepted: EnterAccepted = self
            .call(self.request(Method::POST, url).json(fact))
            .await?;
        Ok(accepted.outbox_id)
    }

    pub async fn confirm_fact(&self, id: &BrainFactId) -> PhoneResult<FactRevision> {
        self.revise_fact(id, CONFIRM).await
    }

    pub async fn pin_fact(&self, id: &BrainFactId) -> PhoneResult<FactRevision> {
        self.revise_fact(id, PIN).await
    }

    pub async fn unpin_fact(&self, id: &BrainFactId) -> PhoneResult<FactRevision> {
        self.revise_fact(id, UNPIN).await
    }

    pub async fn retract_fact(&self, id: &BrainFactId, reason: &str) -> PhoneResult<FactRevision> {
        let url = self.fact_action_url(id, RETRACT)?;
        let body = RetractRequest {
            reason: reason.to_owned(),
        };
        self.call(self.request(Method::POST, url).json(&body)).await
    }

    pub async fn dispute_fact(
        &self,
        id: &BrainFactId,
        reason: &str,
    ) -> PhoneResult<BrainDisputeId> {
        let url = self.fact_action_url(id, DISPUTE)?;
        let body = DisputeRequest {
            reason: reason.to_owned(),
        };
        let created: DisputeCreated = self
            .call(self.request(Method::POST, url).json(&body))
            .await?;
        Ok(created.dispute_id)
    }

    pub async fn erase_fact(&self, id: &BrainFactId) -> PhoneResult<()> {
        let url = self.fact_action_url(id, ERASE)?;
        self.call_empty(self.request(Method::POST, url)).await
    }

    // JSON: fact fields are typed by the fact's kind declaration, which only the
    // instance holds.
    pub async fn edit_fact_fields(
        &self,
        id: &BrainFactId,
        fields: Map<String, Value>,
    ) -> PhoneResult<FactRevision> {
        let url = self.fact_action_url(id, FIELDS)?;
        self.call(
            self.request(Method::PATCH, url)
                .json(&FieldsRequest { fields }),
        )
        .await
    }

    pub async fn approve_brain_proposal(&self, id: &BrainProposalId) -> PhoneResult<()> {
        self.decide_brain_proposal(id, APPROVE).await
    }

    pub async fn reject_brain_proposal(&self, id: &BrainProposalId) -> PhoneResult<()> {
        self.decide_brain_proposal(id, REJECT).await
    }

    async fn revise_fact(
        &self,
        id: &BrainFactId,
        action: &'static str,
    ) -> PhoneResult<FactRevision> {
        let url = self.fact_action_url(id, action)?;
        self.call(self.request(Method::POST, url)).await
    }

    async fn decide_brain_proposal(
        &self,
        id: &BrainProposalId,
        action: &'static str,
    ) -> PhoneResult<()> {
        let id = id.to_string();
        let url = self.url(
            ApiPaths::BRAIN_PROPOSAL_ACTION_ROUTE,
            &[(PROPOSAL_ID, id.as_str()), (ACTION, action)],
        )?;
        self.call_empty(self.request(Method::POST, url)).await
    }
}
