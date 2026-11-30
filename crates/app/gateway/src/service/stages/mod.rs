//! Owned dispatch stages enforce prepare → govern → scan → send ordering.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod governance;
mod outbound;
mod rebind;
mod recall;
pub mod recovery;
mod scanned;

use bytes::Bytes;
use systemprompt_database::DbPool;
use systemprompt_governance::authz::types::{Decision, DenyReason};
use systemprompt_governance::policy::{ChainEntryResult, GovernanceEngine, SECRET_SCAN_ID};
use systemprompt_manifest::services::GatewayConfig;
use systemprompt_wire::ModelLimits;

pub(in crate::service) use self::governance::record_quota_warning;
use self::governance::{PromptEvaluation, evaluate_prompt, record_governance_decision};
pub use self::outbound::as_sent_body;
pub(in crate::service) use self::outbound::record_upstream_failure;
use self::outbound::{
    CtxParts, automatic_prompt_caching, outbound_ctx, passthrough_body, prepared_body,
    resolve_url_images, send_bracketed, strip_caller_identity,
};
pub use self::recall::recall_principal;
pub(in crate::service) use self::recall::{
    RecallApplied, RecallStage, attach_memory_ids, record_recall,
};
pub use self::recovery::PromptRepair;
pub(in crate::service) use self::scanned::SafetyScan;
use super::super::audit::{GatewayAudit, GatewayRequestContext};
use super::super::protocol::canonical::CanonicalRequest;
use super::super::protocol::inbound::InboundAdapter;
use super::super::protocol::outbound::{OutboundOutcome, PreparedBody};
use super::finalize::apply_system_prompt_override;
use super::resolve::ResolvedUpstream;
use super::{DispatchError, GatewayError, GovernanceDenied, HopPolicy, PromptRepairRequired};
use crate::policies::OverridePolicy;

const UNSANITIZABLE_SECRET_MESSAGE: &str = "Secret content could not be safely sanitized; remove \
                                            the affected content or restart with a corrected \
                                            system prompt";
const FALLBACK_REPAIR_LOCATION: &str = "provider_payload";

pub(super) struct UpstreamRelay<'a> {
    pub raw_body: &'a Bytes,
    pub inbound: &'a dyn InboundAdapter,
    pub overrides: &'a OverridePolicy,
    pub recall: RecallStage<'a>,
}

pub(super) struct PreparedDispatch {
    request: CanonicalRequest,
    upstream_model: String,
    model_limits: Option<ModelLimits>,
    automatic_prompt_caching_enabled: bool,
    body: PreparedBody,
    recovery_count: usize,
    memory: RecallApplied,
    policy: HopPolicy,
    presented: Option<Bytes>,
}

pub(super) struct GovernedDispatch(PreparedDispatch);

pub(super) struct ScannedDispatch(PreparedDispatch);

impl PreparedDispatch {
    pub(super) async fn build(
        config: &GatewayConfig,
        upstream: &ResolvedUpstream<'_>,
        mut request: CanonicalRequest,
        audit: &GatewayAudit,
        relay: UpstreamRelay<'_>,
    ) -> Result<Self, DispatchError> {
        let UpstreamRelay {
            raw_body,
            inbound,
            overrides,
            recall: recall_stage,
        } = relay;
        let upstream_model = upstream.hop.upstream_model.clone();
        let policy = upstream.policy;
        let override_descriptor = if policy.rewrites_request() {
            apply_system_prompt_override(
                overrides,
                config,
                &upstream.hop.provider,
                &upstream_model,
                &mut request,
            )
            .await
        } else {
            None
        };
        if let Some(descriptor) = &override_descriptor {
            audit.set_system_prompt_override(descriptor).await;
        }
        let memory = if policy.rewrites_request() {
            recall::apply_team_memory(recall_stage, &mut request, audit).await
        } else {
            RecallApplied::default()
        };
        let model_limits = Some(upstream.model_limits());
        let raw_body = if policy.rewrites_request() {
            passthrough_body(
                raw_body,
                inbound,
                upstream,
                override_descriptor.is_some() || memory.injected,
            )
        } else {
            Some(raw_body)
        };
        if policy.rewrites_request() {
            strip_caller_identity(&mut request);
        }
        resolve_url_images(upstream.hop.wire, &mut request, audit).await?;

        let ctx = outbound_ctx(
            upstream,
            &request,
            CtxParts {
                upstream_model: &upstream_model,
                model_limits,
                automatic_prompt_caching: automatic_prompt_caching(
                    config.automatic_prompt_caching,
                    upstream,
                ),
                forward_headers: &[],
                raw_body,
            },
        );
        let body = prepared_body(upstream, &ctx).map_err(DispatchError::recorded)?;
        let presented = raw_body.filter(|_| !policy.rewrites_request()).cloned();
        audit.set_prepared_body_digest(&body.bytes).await;

        Ok(Self {
            request,
            upstream_model,
            model_limits,
            automatic_prompt_caching_enabled: config.automatic_prompt_caching,
            body,
            recovery_count: 0,
            memory,
            policy,
            presented,
        })
    }
}

impl GovernedDispatch {
    pub(super) async fn enforce(
        mut prepared: PreparedDispatch,
        db: &DbPool,
        ctx: &GatewayRequestContext,
        audit: &GatewayAudit,
        governance: &GovernanceEngine,
    ) -> Result<Self, DispatchError> {
        let PromptEvaluation {
            evaluation,
            call_id,
            session_id,
            recovery_count,
            recovery_locations,
        } = evaluate_prompt(
            governance,
            ctx,
            &mut prepared.request,
            &mut prepared.body,
            prepared.policy.repairs_prompt(),
        )
        .await;

        prepared.recovery_count = recovery_count;
        if recovery_count > 0 {
            audit.set_prepared_body_digest(&prepared.body.bytes).await;
            tracing::warn!(
                ai_request_id = %ctx.ai_request_id,
                recovery_count,
                locations = ?recovery_locations,
                "Gateway sanitized secret-bearing prompt content"
            );
        }

        #[expect(
            clippy::match_same_arms,
            reason = "four distinct governance verdicts that happen to share two bodies; \
                      merging them would delete the reasoning for why each lands where it does"
        )]
        let denied = match &evaluation.decision {
            Decision::Allow { .. } => None,
            Decision::Warn { .. } => None,
            Decision::Deny {
                reason: DenyReason::SecretLeak { .. },
            } => Some(UNSANITIZABLE_SECRET_MESSAGE.to_owned()),
            Decision::Deny { reason } => Some(reason.to_string()),
            Decision::Pending { reason } => Some(reason.to_string()),
        };
        let policy = evaluation
            .chain
            .iter()
            .find(|e| e.result == ChainEntryResult::Fail)
            .map_or_else(
                || "default_allow".to_owned(),
                |e| e.policy_id.as_str().to_owned(),
            );

        record_governance_decision(db, audit, evaluation, call_id, session_id)
            .await
            .map_err(|e| DispatchError::recorded(GatewayError::internal("governance record", e)))?;

        let Some(reason) = denied else {
            return Ok(Self(prepared));
        };
        tracing::warn!(
            ai_request_id = %ctx.ai_request_id,
            user_id = %ctx.user_id,
            policy = %policy,
            reason = %reason,
            "Gateway request denied by governance policy"
        );
        if let Err(e) = audit.fail(&reason).await {
            tracing::warn!(error = %e, "governance-deny audit fail failed");
        }
        Err(governance_denial(policy, reason, recovery_locations))
    }
}

fn governance_denial(policy: String, message: String, mut locations: Vec<String>) -> DispatchError {
    if policy != SECRET_SCAN_ID {
        return DispatchError::recorded(GovernanceDenied { policy, message });
    }
    if locations.is_empty() {
        locations.push(FALLBACK_REPAIR_LOCATION.to_owned());
    }
    DispatchError::recorded(PromptRepairRequired { message, locations })
}

impl ScannedDispatch {
    pub(super) const fn recovery_count(&self) -> usize {
        self.0.recovery_count
    }

    pub(super) const fn memory(&self) -> &RecallApplied {
        &self.0.memory
    }

    pub(super) fn request_model(&self) -> &str {
        self.0.request.model.as_str()
    }

    pub(super) async fn send(
        &self,
        upstream: &ResolvedUpstream<'_>,
        forward_headers: &[(String, String)],
        audit: &GatewayAudit,
    ) -> Result<OutboundOutcome, DispatchError> {
        let prepared = &self.0;
        let ctx = outbound_ctx(
            upstream,
            &prepared.request,
            CtxParts {
                upstream_model: &prepared.upstream_model,
                model_limits: prepared.model_limits,
                automatic_prompt_caching: false,
                forward_headers,
                raw_body: None,
            },
        );
        send_bracketed(
            upstream,
            ctx,
            &prepared.body,
            prepared.request.model.as_str(),
            audit,
        )
        .await
    }
}
