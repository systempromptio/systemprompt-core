//! Persistence of gateway request lifecycle to the AI-request audit trail.
//!
//! [`GatewayAudit`] opens a record when a request arrives (see the `open`
//! submodule), records the canonical messages and request payload, then closes
//! it on completion with token usage, resolved cost, latency, captured tool
//! calls, and the response payload (see the `complete` submodule) — or marks it
//! failed. [`GatewayRequestContext`] carries the identifiers and routing
//! metadata bound to a single request.
//!
//! Two clocks run per request. `latency_ms` is the whole request as the caller
//! experienced it; `upstream_latency_ms` brackets the provider call alone, so
//! gateway overhead is the difference. The upstream bracket closes when the
//! provider response is fully received — for a buffered outcome when the
//! adapter returns, for a streamed one when the upstream event stream
//! terminates — and never reopens, so a request that was retried or recovered
//! reports the attempt that produced the response.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod access_log;
mod admission;
mod clock;
mod complete;
mod fail;
pub mod journal;
pub mod message_text;
pub mod metrics;
mod open;
pub mod payload;
pub mod phases;
mod quota_settlement;
pub mod session;
mod span;
mod tool_results;
pub mod tool_validity;

pub(crate) use admission::PendingFinding;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use systemprompt_ai::models::CatalogHop;
use systemprompt_ai::repository::{
    AiQuotaBucketRepository, AiRequestPayloadRepository, AiRequestRepository,
};
use systemprompt_governance::policy::AccessScope;
use systemprompt_identifiers::{
    AiRequestId, ClientId, ClientSessionId, ContextId, GatewayConversationId, SessionId, TraceId,
    UserId,
};
use systemprompt_manifest::services::catalog::ResolvedHop;
use systemprompt_models::attribution::RequestAttribution;
use systemprompt_models::origin::{ClientEvidence, RequestOrigin};

pub use access_log::GatewayAccessLog;
use clock::UpstreamClock;
pub use tool_results::canonical_tool_result;

impl GatewayRequestContext {
    pub fn open_on(&mut self, hop: &ResolvedHop) {
        hop.provider.as_str().clone_into(&mut self.provider);
        self.hop = Some(CatalogHop {
            credential: hop.credential.id.as_str().to_owned(),
            endpoint: hop.endpoint_ref().to_string(),
        });
    }
}

#[derive(Debug, Clone)]
pub struct GatewayRequestContext {
    pub ai_request_id: AiRequestId,
    pub user_id: UserId,
    pub session_id: Option<SessionId>,
    pub context_id: ContextId,
    pub gateway_conversation_id: Option<GatewayConversationId>,
    pub client_session_id: Option<ClientSessionId>,
    pub trace_id: Option<TraceId>,
    pub access_scope: AccessScope,
    pub client_id: Option<ClientId>,
    pub provider: String,
    pub hop: Option<CatalogHop>,
    pub model: String,
    pub requested_model: Option<String>,
    pub max_tokens: Option<u32>,
    pub is_streaming: bool,
    pub origin: RequestOrigin,
    pub evidence: ClientEvidence,
    pub attribution: RequestAttribution,
    pub api_key_windows: Vec<crate::policies::QuotaWindow>,
    pub access_log: Option<GatewayAccessLog>,
    pub context_bound: bool,
    pub actor: systemprompt_models::auth::RequestActor,
    pub memory: systemprompt_models::origin::MemoryPreference,
}

#[expect(
    missing_debug_implementations,
    reason = "service type holds repository clients that intentionally do not implement Debug"
)]
pub struct GatewayAudit {
    settlement: journal::Settlement,
    journal_lease: std::sync::OnceLock<journal::JournalLease>,
    admission_limit: std::num::NonZeroU32,
    admitted_messages: std::sync::OnceLock<i32>,
    pricing_snapshot: Mutex<Option<systemprompt_manifest::services::ModelPricing>>,
    requests: Arc<AiRequestRepository>,
    payloads: Arc<AiRequestPayloadRepository>,
    context_materializer: Option<systemprompt_traits::DynContextMaterializer>,
    artifact_ingest: Option<systemprompt_extension::mcp::artifacts::DynToolResultIngest>,
    pub ctx: GatewayRequestContext,
    payload_cap_bytes: usize,
    served_model: Mutex<Option<String>>,
    served_provider: Mutex<Option<String>>,
    route_match: Mutex<Option<String>>,
    started_at: Instant,
    upstream: Mutex<UpstreamClock>,
    background: systemprompt_traits::BackgroundTasks,
    logging: systemprompt_logging::LoggingRuntime,
    quota_buckets: AiQuotaBucketRepository,
    quota_reservation: Mutex<Option<crate::quota::QuotaReservation>>,
    admission: Mutex<Option<admission::PendingAdmission>>,
    billing: std::sync::OnceLock<systemprompt_ai::models::BillingSource>,
    tool_validity: Arc<tool_validity::ToolValidityCache>,
    tool_validators: std::sync::OnceLock<Arc<systemprompt_ai::services::tools::ToolArgsValidator>>,
    catalog: Arc<systemprompt_manifest::services::catalog::ResolvedCatalog>,
    recall_observer: std::sync::OnceLock<Arc<dyn systemprompt_extension::brain::MemoryRecall>>,
    session_capture: session::SharedSessionCapture,
    user_turn: std::sync::OnceLock<String>,
}

impl GatewayAudit {
    pub fn new(repos: &super::GatewayRepositories, ctx: GatewayRequestContext) -> Self {
        Self {
            settlement: repos.settlement(),
            journal_lease: std::sync::OnceLock::new(),
            admission_limit: repos.quota_sharding.admission_limit,
            admitted_messages: std::sync::OnceLock::new(),
            pricing_snapshot: Mutex::new(None),
            requests: Arc::clone(&repos.requests),
            payloads: Arc::clone(&repos.payloads),
            context_materializer: repos.context_materializer.clone(),
            artifact_ingest: repos.artifact_ingest.clone(),
            ctx,
            payload_cap_bytes: repos.payload_cap_bytes,
            served_model: Mutex::new(None),
            served_provider: Mutex::new(None),
            route_match: Mutex::new(None),
            started_at: Instant::now(),
            upstream: Mutex::new(UpstreamClock::default()),
            background: repos.background.clone(),
            logging: repos.logging.clone(),
            quota_buckets: repos.quota_buckets.clone(),
            quota_reservation: Mutex::new(None),
            admission: Mutex::new(None),
            billing: std::sync::OnceLock::new(),
            tool_validity: Arc::clone(&repos.tool_validity),
            tool_validators: std::sync::OnceLock::new(),
            catalog: Arc::clone(&repos.catalog),
            recall_observer: std::sync::OnceLock::new(),
            session_capture: repos.brain_session.clone(),
            user_turn: std::sync::OnceLock::new(),
        }
    }

    #[must_use]
    pub const fn opened_at(mut self, at: Instant) -> Self {
        self.started_at = at;
        self
    }

    pub const fn background(&self) -> &systemprompt_traits::BackgroundTasks {
        &self.background
    }

    pub const fn logging(&self) -> &systemprompt_logging::LoggingRuntime {
        &self.logging
    }

    pub async fn set_served_model(&self, model: &str) {
        if model.is_empty() || model == self.ctx.model {
            return;
        }
        if let Ok(mut slot) = self.served_model.lock() {
            *slot = Some(model.to_owned());
        }
        if let Err(e) = self
            .requests
            .update_model(&self.ctx.ai_request_id, model)
            .await
        {
            tracing::warn!(error = %e, "update_model failed");
        }
    }

    pub async fn set_served_hop(&self, hop: &ResolvedHop) {
        let served = admission::OwnedHop {
            provider: hop.provider.as_str().to_owned(),
            credential: hop.credential.id.as_str().to_owned(),
            endpoint: hop.endpoint_ref().to_string(),
        };
        if let Ok(mut slot) = self.served_provider.lock() {
            *slot = Some(served.provider.clone());
        }
        if self.stash_served_hop(&served) {
            return;
        }
        if let Err(e) = self
            .requests
            .update_served_hop(&self.ctx.ai_request_id, served.as_served())
            .await
        {
            tracing::warn!(error = %e, "update_served_hop failed");
        }
    }

    pub(crate) fn served_provider(&self) -> String {
        self.served_provider
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .unwrap_or_else(|| self.ctx.provider.clone())
    }

    pub async fn set_prepared_body_digest(&self, body: &[u8]) {
        let sha256 = payload::digest_hex(body);
        let tools = payload::prepared_tools(body);
        if self.stash_prepared(&sha256, tools.as_ref()) {
            return;
        }
        if let Err(e) = self
            .payloads
            .upsert_prepared(&self.ctx.ai_request_id, &sha256, tools.as_ref())
            .await
        {
            tracing::warn!(error = %e, ai_request_id = %self.ctx.ai_request_id, "prepared body digest write failed");
        }
    }

    pub(super) const fn payload_cap_bytes(&self) -> usize {
        self.payload_cap_bytes
    }

    pub async fn set_system_prompt_override(&self, descriptor: &str) {
        if self.stash_system_prompt_override(descriptor) {
            return;
        }
        if let Err(e) = self
            .requests
            .update_system_prompt_override(&self.ctx.ai_request_id, descriptor)
            .await
        {
            tracing::warn!(error = %e, "update_system_prompt_override failed");
        }
    }

    pub async fn set_route_match(&self, descriptor: &str) {
        if let Ok(mut slot) = self.route_match.lock() {
            *slot = Some(descriptor.to_owned());
        }
        if self.stash_route_match(descriptor) {
            return;
        }
        if let Err(e) = self
            .requests
            .update_route_match(&self.ctx.ai_request_id, descriptor)
            .await
        {
            tracing::warn!(error = %e, "update_route_match failed");
        }
    }
}
