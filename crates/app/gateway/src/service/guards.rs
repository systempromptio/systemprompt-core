//! Pre-dispatch rate-window, quota and extension guard enforcement.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_database::DbPool;
use systemprompt_manifest::services::QuotaFaultMode;
use systemprompt_traits::RepositoryError;

use super::super::protocol::canonical::CanonicalRequest;
use super::super::{GatewayAudit, GatewayRepositories, quota};
use super::resolve::ResolvedUpstream;
use super::stages::record_quota_warning;
use super::{DispatchError, GatewayError, GuardForbidden, GuardUnavailable, QuotaExceeded};
use crate::policies::{GatewayPolicySpec, QuotaWindow};

#[derive(Debug, Clone, Copy)]
pub(super) struct QuotaAdmission<'a> {
    pub(super) policy: &'a GatewayPolicySpec,
    pub(super) fault_mode: QuotaFaultMode,
    pub(super) estimate: quota::QuotaEstimate,
    pub(super) pricing: systemprompt_manifest::services::ModelPricing,
    pub(super) output_floor: u32,
}

const MAX_OUTPUT_LOWERINGS: u8 = 2;

#[derive(Debug, Clone, Copy)]
pub(super) struct Priced<'a> {
    pub(super) raw_body_len: usize,
    pub(super) pricing: &'a systemprompt_manifest::services::ModelPricing,
}

impl<'a> QuotaAdmission<'a> {
    pub(super) fn for_request(
        policy: &'a GatewayPolicySpec,
        fault_mode: QuotaFaultMode,
        upstream: &ResolvedUpstream<'_>,
        request: &CanonicalRequest,
        priced: Priced<'_>,
    ) -> Self {
        let model_limits = Some(upstream.model_limits());
        Self {
            policy,
            fault_mode,
            estimate: quota::estimate(
                priced.raw_body_len,
                request.max_tokens,
                model_limits.as_ref(),
                priced.pricing,
            ),
            pricing: *priced.pricing,
            output_floor: output_floor(request),
        }
    }
}

// Why: Anthropic refuses a request whose `max_tokens` does not exceed its
// thinking budget, so a lowered ceiling keeps the budget plus visible output.
fn output_floor(request: &CanonicalRequest) -> u32 {
    let thinking = request
        .reasoning
        .thinking
        .as_ref()
        .and_then(|thinking| thinking.budget_tokens)
        .unwrap_or(0);
    quota::MIN_OUTPUT_TOKENS.saturating_add(thinking)
}

pub(super) async fn enforce_quota(
    db: &DbPool,
    repos: &GatewayRepositories,
    audit: &GatewayAudit,
    mut admission: QuotaAdmission<'_>,
) -> Result<Option<u32>, DispatchError> {
    let rate_charges =
        super::rate::enforce_rate_windows(repos, audit, admission.policy, admission.fault_mode)
            .await?;
    let requested = admission.estimate.output_tokens;
    let mut lowerings = 0_u8;
    let (decision, reservation) = loop {
        let outcome = match reserve(repos, audit, admission).await {
            Ok(outcome) => outcome,
            Err(e) => {
                rate_charges.refund(repos).await;
                return Err(DispatchError::Recorded(GatewayError::internal(
                    "quota precheck failed",
                    e,
                )));
            },
        };
        let (decision, reservation) = match outcome {
            quota::ReserveOutcome::Admitted(reservation) => {
                audit.set_quota_reservation(reservation);
                return Ok(lowered_ceiling(
                    audit,
                    requested,
                    admission.estimate.output_tokens,
                ));
            },
            quota::ReserveOutcome::Denied {
                decision,
                reservation,
            } => (decision, reservation),
        };
        let Some(estimate) = lowered_estimate(&admission, &decision, lowerings) else {
            break (decision, reservation);
        };
        revoke_charge(repos, &reservation).await;
        admission.estimate = estimate;
        lowerings = lowerings.saturating_add(1);
    };
    count_denial(&decision, admission.policy);
    if admission.policy.quota_mode.is_warn() {
        audit.set_quota_reservation(reservation);
        return admit_in_warn_mode(db, audit, &decision)
            .await
            .map(|()| None);
    }
    revoke_charge(repos, &reservation).await;
    rate_charges.refund(repos).await;
    let msg = decision.message;
    if let Err(e) = audit.fail(&msg).await {
        tracing::warn!(error = %e, "quota audit fail failed");
    }
    Err(DispatchError::recorded(QuotaExceeded {
        message: msg,
        retry_after_seconds: i32::try_from(decision.detail.retry_after_seconds).unwrap_or(i32::MAX),
        detail: Some(decision.detail),
    }))
}

// Why: warn mode admits a breach as it is, so only an enforced denial is
// retried with less output; the retries are bounded because another request
// can take the room between the revocation and the second reservation.
fn lowered_estimate(
    admission: &QuotaAdmission<'_>,
    decision: &quota::QuotaDecision,
    lowerings: u8,
) -> Option<quota::QuotaEstimate> {
    if admission.policy.quota_mode.is_warn() || lowerings >= MAX_OUTPUT_LOWERINGS {
        return None;
    }
    quota::afforded(
        admission.estimate,
        &decision.detail,
        &admission.pricing,
        admission.output_floor,
    )
}

fn lowered_ceiling(audit: &GatewayAudit, requested: u32, admitted: u32) -> Option<u32> {
    if admitted >= requested {
        return None;
    }
    tracing::info!(
        ai_request_id = %audit.ctx.ai_request_id,
        requested,
        admitted,
        "Gateway lowered the request's output ceiling to what its quota window affords"
    );
    Some(admitted)
}

async fn revoke_charge(repos: &GatewayRepositories, reservation: &quota::QuotaReservation) {
    if let quota::AccountingOutcome::Faulted { message } =
        quota::revoke(&repos.quota_buckets, reservation).await
    {
        tracing::warn!(reason = %message, "denied request's quota charge was not revoked");
    }
}

async fn reserve(
    repos: &GatewayRepositories,
    audit: &GatewayAudit,
    admission: QuotaAdmission<'_>,
) -> Result<quota::ReserveOutcome, RepositoryError> {
    let ctx = &audit.ctx;
    let windows: Vec<QuotaWindow> = admission
        .policy
        .quota_windows
        .iter()
        .chain(&ctx.api_key_windows)
        .cloned()
        .collect();
    quota::precheck_and_reserve(
        &repos.quota_buckets,
        quota::ReserveParams {
            providers: &repos.subject_providers,
            subjects: quota::QuotaSubjects {
                user_id: &ctx.user_id,
                api_key_id: ctx.attribution.api_key_id.as_ref(),
                attribution: &ctx.attribution,
            },
            windows: &windows,
            fault_mode: admission.fault_mode,
            estimate: admission.estimate,
            sharding: repos.quota_sharding,
        },
    )
    .await
}

async fn admit_in_warn_mode(
    db: &DbPool,
    audit: &GatewayAudit,
    decision: &quota::QuotaDecision,
) -> Result<(), DispatchError> {
    tracing::warn!(
        ai_request_id = %audit.ctx.ai_request_id,
        user_id = %audit.ctx.user_id,
        window_seconds = decision.window_seconds,
        reason = %decision.message,
        "Gateway quota window exhausted in warn mode; allowing the request"
    );
    record_quota_warning(db, audit, &decision.message)
        .await
        .map_err(|e| {
            DispatchError::Recorded(GatewayError::internal("quota warning record failed", e))
        })
}

fn count_denial(decision: &quota::QuotaDecision, policy: &GatewayPolicySpec) {
    let mode = if policy.quota_mode.is_warn() {
        "warn"
    } else {
        "enforce"
    };
    metrics::counter!(
        "systemprompt_quota_denials_total",
        "subject_kind" => decision.detail.subject.clone(),
        "dimension" => decision.detail.dimension.map_or("unevaluated", quota::QuotaDimension::as_str),
        "mode" => mode,
    )
    .increment(1);
}

pub(super) async fn enforce_request_guards(
    opened: &super::OpenedDispatch<'_>,
) -> Result<(), DispatchError> {
    let guards = &opened.engines.guards;
    let (db, user_id, upstream, request, audit) = (
        opened.db,
        &opened.ctx.user_id,
        &opened.upstream,
        &opened.request,
        &opened.audit,
    );
    if guards.is_empty() {
        return Ok(());
    }
    let route_id = upstream.route_id.as_ref();
    let guard_request = systemprompt_extension::GatewayGuardRequest {
        user_id,
        model: &request.model,
        route_id,
        provider: &upstream.hop.provider,
        streaming: request.stream,
        attribution: &audit.ctx.attribution,
        api_key_id: audit.ctx.attribution.api_key_id.as_ref(),
    };
    let outcome = if db.pool().is_closed() {
        Err(systemprompt_extension::GatewayDenyReason::unavailable(
            "Request guards require a database connection",
        ))
    } else {
        guards.run(db.as_ref(), &guard_request).await
    };
    let Err(deny) = outcome else {
        return Ok(());
    };
    tracing::warn!(
        user_id = %user_id,
        model = %request.model,
        route_id = ?route_id,
        kind = ?deny.kind,
        reason = %deny.message,
        "Gateway request denied by request guard"
    );
    if let Err(e) = audit.fail(&deny.message).await {
        tracing::warn!(error = %e, "request-guard audit fail failed");
    }
    let inner: GatewayError = match deny.kind {
        systemprompt_extension::GatewayDenyKind::Unavailable => GuardUnavailable {
            message: deny.message,
            retry_after_seconds: deny.retry_after_seconds,
        }
        .into(),
        systemprompt_extension::GatewayDenyKind::Forbidden => GuardForbidden {
            message: deny.message,
        }
        .into(),
        // Why: the enum is non_exhaustive, and a denial whose kind this build
        // does not know must still deny rather than fall through to a send.
        _ => QuotaExceeded {
            message: deny.message,
            retry_after_seconds: deny.retry_after_seconds,
            detail: None,
        }
        .into(),
    };
    Err(DispatchError::Recorded(inner))
}
