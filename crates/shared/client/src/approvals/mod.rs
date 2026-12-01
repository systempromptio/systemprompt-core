//! Approvals: the caller's pending held calls, one of them, and the
//! decision on it.
//!
//! A decision is idempotent on the instance: the first one is recorded, a
//! later one (or one on a call another client decided first) receives the
//! recorded outcome, and one after the call's expiry receives a timeout. The
//! caller reads which from [`ApprovalDecisionResponse::recording`]. An allow
//! names the input hash of the view it was given on, so the instance refuses
//! it when the held call's input is not the one shown.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use reqwest::Method;
use systemprompt_identifiers::CallId;
use systemprompt_models::ApiPaths;
use systemprompt_models::sessions::{
    ApprovalDecision, ApprovalDecisionRequest, ApprovalDecisionResponse, ApprovalView,
    PendingApprovals,
};

use crate::phone::{PhoneClient, PhoneResult};

const CALL_ID: &str = "call_id";

impl PhoneClient {
    pub async fn pending_approvals(&self) -> PhoneResult<PendingApprovals> {
        let url = self.url(ApiPaths::APPROVALS, &[])?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn read_approval(&self, call_id: &CallId) -> PhoneResult<ApprovalView> {
        let url = self.url(ApiPaths::APPROVAL_ROUTE, &[(CALL_ID, call_id.as_str())])?;
        self.call(self.request(Method::GET, url)).await
    }

    pub async fn decide_approval(
        &self,
        shown: &ApprovalView,
        decision: ApprovalDecision,
    ) -> PhoneResult<ApprovalDecisionResponse> {
        let url = self.url(
            ApiPaths::APPROVAL_DECISION_ROUTE,
            &[(CALL_ID, shown.call_id.as_str())],
        )?;
        let allows = !matches!(decision, ApprovalDecision::Deny { .. });
        let input_hash = (allows && !shown.input_hash.is_empty()).then(|| shown.input_hash.clone());
        self.call(
            self.request(Method::POST, url)
                .json(&ApprovalDecisionRequest {
                    decision,
                    input_hash,
                }),
        )
        .await
    }
}
