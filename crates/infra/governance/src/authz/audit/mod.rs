//! Audit sink for authorization decisions.
//!
//! Every decision made *inside core* (webhook fault, default deny,
//! unrestricted allow) flows through an [`AuthzAuditSink`] so it lands in the
//! same `governance_decisions` table the extension's `POST /govern/authz`
//! handler writes to. Successful webhook round-trips are audited by the
//! extension itself (single writer per code path); core's sink only records
//! decisions the extension never sees, among them an agent hard-rule refusal
//! of a document write, which the document access service records through
//! [`DbAuditSink::try_record`] so a failed write reaches the caller.
//!
//! [`NullAuditSink`] is the bootstrap default — it exists so unit tests and
//! pre-database bootstrap stages can install hooks without a `DbPool`.
//! Production replaces it with [`DbAuditSink`] once the database is available.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod analytics;
mod db_sink;
mod repository;

use async_trait::async_trait;

use super::types::{AuthzDecision, AuthzRequest};

pub use analytics::{
    DecisionAggregate, DecisionAnalyticsRepository, DecisionDimension, DecisionFilter,
    DecisionReferenceSuggestion, DecisionRow, DecisionSeriesPoint,
};
pub use db_sink::DbAuditSink;
pub use repository::{
    AUDIT_WRITE_FAILED_TOTAL, GovernanceDecisionRecord, GovernanceDecisionRepository,
    GovernanceWarningRow, UserGovernanceDecisionRow, insert_governance_decision,
    list_governance_warnings, list_trace_ids_with_decision, list_user_governance_decisions,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthzSource {
    WebhookFault,
    DenyAllDefault,
    AllowAllUnrestricted,
    ExtensionHook,
    RuleBased,
    AgentHardRule,
}

impl AuthzSource {
    pub const fn policy(self) -> &'static str {
        match self {
            Self::WebhookFault => "authz_hook_fault",
            Self::DenyAllDefault => "authz_default_deny",
            Self::AllowAllUnrestricted => "authz_unrestricted",
            Self::ExtensionHook => "authz_extension_hook",
            Self::RuleBased => "authz_rule_based",
            Self::AgentHardRule => "agent_hard_rule",
        }
    }
}

/// `#[async_trait]`: this trait is consumed as `Arc<dyn AuthzAuditSink>` by
/// every hook implementation, so it must be `dyn`-compatible — native
/// `async fn` in traits is not yet object-safe.
#[async_trait]
pub trait AuthzAuditSink: Send + Sync + std::fmt::Debug {
    async fn record(&self, req: &AuthzRequest, decision: &AuthzDecision, source: AuthzSource);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NullAuditSink;

#[async_trait]
impl AuthzAuditSink for NullAuditSink {
    async fn record(&self, _req: &AuthzRequest, _decision: &AuthzDecision, _source: AuthzSource) {}
}
