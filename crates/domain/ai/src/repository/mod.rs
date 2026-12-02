//! Repository layer for AI domain persistence.
//!
//! Every type here owns `SQLx` queries against the AI domain tables
//! (`ai_requests`, `ai_request_messages`, `ai_tool_calls`,
//! `ai_request_payloads`, `ai_request_client_evidence`, `ai_quota_buckets`,
//! `ai_safety_findings`, `ai_gateway_policies`,
//! `ai_gateway_thought_signatures`, `user_provider_credentials`).
//!
//! All repositories return [`systemprompt_traits::RepositoryError`]. Services
//! are the only callers — repositories never execute application logic.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod ai_gateway_policies;
pub mod ai_quota_buckets;
pub mod ai_request_client_evidence;
pub mod ai_request_payloads;
pub mod ai_requests;
pub mod ai_safety_findings;
pub mod ai_usage_anomaly;
pub mod catalog_migration;
pub mod request_analytics;
pub mod thought_signatures;
pub mod usage_report;
pub mod user_provider_credentials;

use systemprompt_database::DbPool;
use systemprompt_security::at_rest::AtRestCipher;

pub use ai_gateway_policies::{AiGatewayPolicyRepository, GatewayPolicyRow, GatewayPolicyWrite};
pub use ai_quota_buckets::{
    AiQuotaBucketRepository, IncrementParams, QuotaBucketDelta, QuotaBucketState,
    QuotaSubjectUsage, QuotaUsageRepository, QuotaWindowKey,
};
pub use ai_request_client_evidence::AiRequestClientEvidenceRepository;
pub use ai_request_payloads::{
    AiRequestPayload, AiRequestPayloadRepository, PreparedPayload, UpsertPayloadParams,
};
pub use ai_requests::{
    AdmissionWrite, AiRequestRepository, InsertToolCallParams, PreparedDigest, RequestChildCounts,
    RequestMessageRow,
};
pub use ai_safety_findings::{
    AiSafetyFindingRepository, InsertSafetyFinding, SafetyFindingFilter, SafetyFindingRow,
    SafetyFindingSummary,
};
pub use ai_usage_anomaly::{AiUsageAnomalyRepository, HourlyUsageProfile};
pub use catalog_migration::CatalogMigrationRepository;
pub use request_analytics::{
    AiRequestAggregate, AiRequestAnalyticsRepository, AiRequestDimension, AiRequestFilter,
    AiRequestReference, AiRequestReferenceKind, AiRequestRow, AiRequestSeriesPoint, LatencyBucket,
    ReferenceSuggestion, ToolCallCount,
};
pub use thought_signatures::AiThoughtSignatureRepository;
pub use usage_report::AiUsageReportRepository;
pub use user_provider_credentials::{
    CREDENTIALS_OWNER, UserProviderCredentialMeta, UserProviderCredentialRepository,
};

#[derive(Debug, Clone)]
pub struct AiRepositories {
    pub requests: AiRequestRepository,
    pub payloads: AiRequestPayloadRepository,
    pub gateway_policies: AiGatewayPolicyRepository,
    pub quota_buckets: AiQuotaBucketRepository,
    pub quota_usage: QuotaUsageRepository,
    pub safety_findings: AiSafetyFindingRepository,
    pub thought_signatures: AiThoughtSignatureRepository,
    pub user_provider_credentials: UserProviderCredentialRepository,
}

/// The two stores an [`AiService`](crate::AiService) writes its request
/// audit to; they need no at-rest cipher, so a spawned agent holds them
/// without the encryption master key.
#[derive(Debug, Clone)]
pub struct AiRequestRepositories {
    pub requests: AiRequestRepository,
    pub payloads: AiRequestPayloadRepository,
}

impl AiRequestRepositories {
    pub fn new(db: &DbPool) -> Self {
        Self {
            requests: AiRequestRepository::new(db),
            payloads: AiRequestPayloadRepository::new(db),
        }
    }
}

impl AiRepositories {
    pub fn new(db: &DbPool, cipher: AtRestCipher) -> Self {
        Self {
            requests: AiRequestRepository::new(db),
            payloads: AiRequestPayloadRepository::new(db),
            gateway_policies: AiGatewayPolicyRepository::new(db),
            quota_buckets: AiQuotaBucketRepository::new(db),
            quota_usage: QuotaUsageRepository::new(db),
            safety_findings: AiSafetyFindingRepository::new(db),
            thought_signatures: AiThoughtSignatureRepository::new(db),
            user_provider_credentials: UserProviderCredentialRepository::new(db, cipher),
        }
    }

    #[must_use]
    pub fn request_audit(&self) -> AiRequestRepositories {
        AiRequestRepositories {
            requests: self.requests.clone(),
            payloads: self.payloads.clone(),
        }
    }
}
