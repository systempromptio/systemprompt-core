//! Pre-dispatch extension request-guard enforcement.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use super::{DispatchError, GatewayError, GuardForbidden, GuardUnavailable, QuotaExceeded};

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
