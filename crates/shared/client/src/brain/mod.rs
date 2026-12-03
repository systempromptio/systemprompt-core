//! The brain: the organisation's revisioned facts and the proposals its
//! analyses draft, over the instance's `/api/v1/brain` routes.
//!
//! Which of these a caller may do is the instance's decision. A brain the
//! instance has not enabled answers every route `404` with the
//! `brain_disabled` key, which reaches the caller as
//! [`PhoneError::NotFound`](crate::PhoneError::NotFound).
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod writes;

use reqwest::Method;
use systemprompt_identifiers::BrainFactId;
use systemprompt_models::ApiPaths;
use systemprompt_models::brain::client::{FactPage, FactQuery, FactWhy};
use systemprompt_models::brain::{BrainFact, BrainProposal, FactRevision};
use url::Url;

use crate::phone::{PhoneClient, PhoneResult};

const FACT_ID: &str = "fact_id";
const ACTION: &str = "action";
const TIMELINE: &str = "timeline";
const WHY: &str = "why";

impl PhoneClient {
    pub async fn list_facts(&self, query: &FactQuery) -> PhoneResult<FactPage> {
        let url = self.url(ApiPaths::BRAIN_FACTS, &[])?;
        self.call(self.request(Method::GET, url).query(&query.pairs()))
            .await
    }

    pub async fn read_fact(&self, id: &BrainFactId) -> PhoneResult<BrainFact> {
        let url = self.url(ApiPaths::BRAIN_FACT_ROUTE, &[(FACT_ID, id.as_str())])?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn fact_timeline(&self, id: &BrainFactId) -> PhoneResult<Vec<FactRevision>> {
        let url = self.fact_action_url(id, TIMELINE)?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn fact_why(&self, id: &BrainFactId) -> PhoneResult<FactWhy> {
        let url = self.fact_action_url(id, WHY)?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn list_brain_proposals(&self) -> PhoneResult<Vec<BrainProposal>> {
        let url = self.url(ApiPaths::BRAIN_PROPOSALS, &[])?;
        self.call(self.request(Method::GET, url)).await
    }

    fn fact_action_url(&self, id: &BrainFactId, action: &'static str) -> PhoneResult<Url> {
        self.url(
            ApiPaths::BRAIN_FACT_ACTION_ROUTE,
            &[(FACT_ID, id.as_str()), (ACTION, action)],
        )
    }
}
