//! Approvals: the caller's pending held calls, one of them, and the
//! decision on it.
//!
//! A decision is idempotent on the instance: the first one is recorded, a
//! later one (or one on a call another client decided first) receives the
//! recorded outcome, and one after the call's expiry receives a timeout. The
//! caller reads which from [`ApprovalDecisionResponse::recording`].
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
    /// The caller's held calls still waiting for a decision.
    pub async fn pending_approvals(&self) -> PhoneResult<PendingApprovals> {
        let url = self.url(ApiPaths::APPROVALS, &[])?;
        self.call(self.request(Method::GET, url)).await
    }

    /// One held call, pending or decided.
    pub async fn read_approval(&self, call_id: &CallId) -> PhoneResult<ApprovalView> {
        let url = self.url(ApiPaths::APPROVAL_ROUTE, &[(CALL_ID, call_id.as_str())])?;
        self.call(self.request(Method::GET, url)).await
    }

    /// Sends one decision. The response says whether it was
    /// `Recorded`, met a call already decided (`AlreadyDecided`, with
    /// that outcome), or arrived after the call `Expired`.
    pub async fn decide_approval(
        &self,
        call_id: &CallId,
        decision: ApprovalDecision,
    ) -> PhoneResult<ApprovalDecisionResponse> {
        let url = self.url(
            ApiPaths::APPROVAL_DECISION_ROUTE,
            &[(CALL_ID, call_id.as_str())],
        )?;
        self.call(
            self.request(Method::POST, url)
                .json(&ApprovalDecisionRequest { decision }),
        )
        .await
    }
}
