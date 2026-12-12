//! Gateway dispatch entry point: route resolution, policy and quota checks,
//! upstream send, and response finalization.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.
#![expect(
    clippy::clone_on_ref_ptr,
    reason = "Arc::clone usage is intentional and ergonomic in this gateway dispatch path"
)]

pub mod abandon;
mod admission;
pub mod chain_plan;
mod client_session;
pub mod credentials;
mod error;
pub mod failover;
pub mod finalize;
mod guards;
pub mod hop_policy;
mod opening;
mod pricing;
mod rate;
mod request_guards;
pub mod resolve;
pub mod route_match;
pub mod stages;
mod traced;
pub mod upstream_refusal;

pub use self::error::{
    ContextWindowExceeded, DispatchError, GatewayError, GovernanceDenied, GuardForbidden,
    GuardUnavailable, PolicyDenied, PromptRepairRequired, QuotaExceeded, SafetyBlocked,
    upstream_status,
};
pub(super) use self::finalize::run_response_safety_scan;
pub use self::hop_policy::HopPolicy;

use std::sync::Arc;

use axum::body::Body;
use axum::response::Response;
use bytes::Bytes;
use systemprompt_database::DbPool;
use systemprompt_manifest::services::GatewayConfig;
use systemprompt_manifest::services::catalog::ResolvedCatalog;

use self::abandon::AbandonGuard;
use self::admission::{admitted, decorate};
use self::client_session::with_client_session;
use self::failover::FailoverSend;
use self::finalize::{FinalizeCtx, finalize};
use self::guards::enforce_quota;
use self::opening::{dispatch_policy, open_audit};
use self::pricing::{dispatch_pricing, trace_dispatch};
use self::request_guards::enforce_request_guards;
use self::resolve::{ResolvedUpstream, UpstreamQuery, resolve_upstream};
use self::stages::{
    GovernedDispatch, PreparedDispatch, RecallStage, ScannedDispatch, UpstreamRelay,
};
use self::traced::send_traced;
use super::audit::phases::GatewayPhase;
use super::audit::{GatewayAudit, GatewayRequestContext};
use super::protocol::canonical::CanonicalRequest;
use super::protocol::inbound::InboundAdapter;
use crate::policies::GatewayPolicySpec;
use crate::registry::GatewayEngines;
use systemprompt_governance::policy::GovernanceEngine;

pub const REQUEST_ID_HEADER: &str = "x-systemprompt-request-id";

#[derive(Debug, Clone, Copy)]
pub struct GatewayService;

#[derive(Debug)]
pub struct DispatchInputs {
    pub request: CanonicalRequest,
    pub raw_body: Bytes,
    pub ctx: GatewayRequestContext,
    pub inbound: Arc<dyn InboundAdapter>,
    pub forward_headers: Vec<(String, String)>,
    pub identity_headers: Vec<(String, String)>,
    pub caller_auth: Option<systemprompt_ai::PresentedCredential>,
    pub trace_sampled: Option<bool>,
    pub governance: Arc<GovernanceEngine>,
    pub engines: Arc<GatewayEngines>,
}

impl GatewayService {
    pub async fn dispatch(
        config: &GatewayConfig,
        catalog: &ResolvedCatalog,
        db: &DbPool,
        repos: &super::GatewayRepositories,
        inputs: DispatchInputs,
    ) -> Result<Response<Body>, DispatchError> {
        let DispatchInputs {
            request,
            raw_body,
            mut ctx,
            inbound,
            forward_headers,
            identity_headers,
            caller_auth,
            trace_sampled,
            governance,
            engines,
        } = inputs;
        let policy = dispatch_policy(repos, &ctx, config.quota_fault_mode).await?;
        let stream_usage = inbound.wants_stream_usage(&raw_body);
        let ai_request_id = ctx.ai_request_id.clone();
        let owner = credentials::KeyOwner {
            credentials: repos.user_provider_credentials.clone(),
            user_id: ctx.user_id.clone(),
            caller_auth,
        };
        let upstream = resolve_upstream(
            catalog,
            &engines,
            UpstreamQuery {
                request: &request,
                attribution: &ctx.attribution,
                ai_request_id: &ai_request_id,
                owner,
                sent: chain_plan::SentBody::measure(inbound.passthrough_wire(), &raw_body),
                format: inbound.wire_name(),
                spoken: inbound.spoken_wire(),
            },
        )
        .await?;
        let forward_headers = with_client_session(
            forward_headers,
            ctx.client_session_id.as_ref(),
            ctx.session_id.as_ref(),
        );
        let pricing = dispatch_pricing(&upstream);
        ctx.open_on(&upstream.hop);

        trace_dispatch(&ctx, &request, &upstream);
        let audit = open_audit(repos, &ctx, &request, &raw_body, &identity_headers).await?;
        let admitted = Arc::clone(&audit);
        let mut guard = AbandonGuard::arm(Arc::clone(&audit));
        let result = Box::pin(dispatch_opened(OpenedDispatch {
            config,
            db,
            repos,
            audit,
            policy,
            stream_usage,
            ai_request_id,
            upstream,
            pricing,
            request,
            raw_body,
            ctx,
            inbound,
            forward_headers,
            trace_sampled,
            governance,
            engines,
        }))
        .await;
        // Why: every `Err` from the opened dispatch has already recorded itself
        // on the audit row, and an `Ok` has handed the row to its completion
        // task or stream tap. The guard is for the third outcome — the future
        // being dropped before it returns either.
        guard.disarm();
        if result.is_err()
            && let Err(error) = admitted.commit_admission().await
        {
            tracing::error!(%error, "Gateway admission write failed after a recorded error");
        }
        result
    }
}

struct OpenedDispatch<'a> {
    config: &'a GatewayConfig,
    db: &'a DbPool,
    repos: &'a super::GatewayRepositories,
    audit: Arc<GatewayAudit>,
    policy: GatewayPolicySpec,
    stream_usage: bool,
    ai_request_id: systemprompt_identifiers::AiRequestId,
    upstream: ResolvedUpstream<'a>,
    pricing: systemprompt_manifest::services::ModelPricing,
    request: CanonicalRequest,
    raw_body: Bytes,
    ctx: GatewayRequestContext,
    inbound: Arc<dyn InboundAdapter>,
    forward_headers: Vec<(String, String)>,
    trace_sampled: Option<bool>,
    governance: Arc<GovernanceEngine>,
    engines: Arc<GatewayEngines>,
}

async fn admit(opened: &OpenedDispatch<'_>) -> Result<Option<u32>, DispatchError> {
    let audit = &opened.audit;
    audit.bill_to(opened.upstream.billing);
    audit
        .pin_pricing(opened.pricing)
        .map_err(|e| DispatchError::PreAudit(GatewayError::internal("pricing pin failed", e)))?;

    if let Some(descriptor) = opened.upstream.route_match_descriptor.as_deref() {
        audit.set_route_match(descriptor).await;
    }

    let admission = guards::QuotaAdmission::for_request(
        &opened.policy,
        opened.config.quota_fault_mode,
        &opened.upstream,
        &opened.request,
        guards::Priced {
            raw_body_len: opened.raw_body.len(),
            pricing: &opened.pricing,
        },
    );
    let output_ceiling = enforce_quota(opened.db, opened.repos, audit, admission).await?;
    enforce_request_guards(opened).await?;
    Ok(output_ceiling)
}

async fn dispatch_opened(opened: OpenedDispatch<'_>) -> Result<Response<Body>, DispatchError> {
    let admission_started = std::time::Instant::now();
    let output_ceiling = admit(&opened).await?;
    let OpenedDispatch {
        config,
        db,
        repos,
        audit,
        policy,
        stream_usage,
        ai_request_id,
        upstream,
        pricing: _,
        mut request,
        raw_body,
        ctx,
        inbound,
        forward_headers,
        trace_sampled,
        governance,
        engines,
    } = opened;
    request.max_tokens = output_ceiling.unwrap_or(request.max_tokens);

    let prepared = PreparedDispatch::build(
        config,
        &upstream,
        request,
        &audit,
        UpstreamRelay {
            raw_body: &raw_body,
            inbound: inbound.as_ref(),
            overrides: &engines.override_engine,
            recall: RecallStage {
                engine: engines.memory_recall.as_ref(),
                ctx: &ctx,
                profile: &repos.brain_recall,
            },
        },
    )
    .await?;
    let governed = GovernedDispatch::enforce(prepared, db, &ctx, &audit, &governance).await?;
    let scan = stages::SafetyScan {
        scanners: &engines.scanner_registry,
        safety: &policy.safety,
    };
    let mut scanned =
        ScannedDispatch::enforce(governed, repos, scan, &ai_request_id, &audit).await?;
    admitted(&audit, &engines, &scanned).await?;
    crate::audit::phases::record(GatewayPhase::Admission, admission_started.elapsed());

    let send = FailoverSend {
        engines: &engines,
        primary: &upstream,
        forward_headers: &forward_headers,
        ai_request_id: &ai_request_id,
        audit: &audit,
    };
    let outcome = send_traced(&mut scanned, send, &ctx, trace_sampled).await?;

    let response = finalize(
        outcome,
        FinalizeCtx {
            audit: Arc::clone(&audit),
            db: db.clone(),
            repos: repos.clone(),
            ai_request_id: ai_request_id.clone(),
            policy,
            quota_fault_mode: config.quota_fault_mode,
            inbound,
            request_model: scanned.request_model().to_owned(),
            stream_usage,
            scanners: Arc::clone(&engines.scanner_registry),
        },
    )
    .await;
    Ok(decorate(response, &scanned, &ai_request_id))
}
