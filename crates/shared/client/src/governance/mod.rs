//! Governance: the signed-in user's own decisions, every tool call the
//! govern hook decided for them, newest first.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_models::ApiPaths;
use systemprompt_models::bridge::governance_decisions::{
    GovernanceDecisionList, GovernanceDecisionQuery,
};

use crate::phone::{PhoneClient, PhoneResult};

impl PhoneClient {
    pub async fn governance_decisions(
        &self,
        query: &GovernanceDecisionQuery,
    ) -> PhoneResult<GovernanceDecisionList> {
        let url = self.url(ApiPaths::PUBLIC_HOOKS_DECISIONS, &[])?;
        self.call(self.request(Method::GET, url).query(query)).await
    }
}
