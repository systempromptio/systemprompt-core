//! Holding a caller's governed call through the held-call ledger.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::time::Duration;

use systemprompt_governance::policy::{ApprovalSettings, GovernanceEngine};
use systemprompt_identifiers::McpServerId;
use systemprompt_models::RequestContext;
use systemprompt_runtime::AppContext;
use systemprompt_traits::{ConfigWatch, HoldOutcome, HoldRequest};

use super::super::super::external_governance::{Settled, record_admission};
use super::super::unidentified::UNIDENTIFIED;
use super::{CallerCall, HELD_CALL_POLICY, Settlement};

pub(super) async fn hold(
    ctx: &AppContext,
    caller: &RequestContext,
    call: &CallerCall<'_>,
    rule: &str,
) -> Settlement {
    if !super::super::approval::enabled_internal(ctx, call.service) {
        return Settlement::Refuse(
            "approval_server_disabled",
            "the server is no longer an enabled internal server, so no approval admits a call to it"
                .to_owned(),
        );
    }
    let (Some(ledger), Ok(server)) = (
        super::super::approval::ledger(ctx, call.service),
        McpServerId::try_new(call.service.as_str()),
    ) else {
        return unavailable();
    };
    if caller.is_anonymous() {
        return Settlement::Refuse(
            UNIDENTIFIED,
            "a governed tools/call needs an authenticated caller".to_owned(),
        );
    }
    let Some(settings) = approval_settings(ctx) else {
        return unavailable();
    };
    let request = HoldRequest {
        owner: caller.user_id(),
        server: &server,
        tool: call.tool,
        arguments: call.arguments,
        rule,
        wait: if call.asks_owner {
            Duration::ZERO
        } else {
            Duration::from_secs(settings.hold_seconds)
        },
        expiry: Duration::from_secs(settings.expiry_seconds),
    };
    match ledger.hold(request).await {
        Ok(HoldOutcome::Admitted(call_id)) => {
            let record = Settled {
                service: call.service,
                tool: call.tool.as_str(),
                policy: HELD_CALL_POLICY,
                detail: format!("held call {call_id}"),
            };
            if record_admission(ctx, caller, &record).await {
                Settlement::Forward
            } else {
                Settlement::Refuse(
                    "approval_unrecorded",
                    "the call's admission could not be recorded".to_owned(),
                )
            }
        },
        Ok(HoldOutcome::Pending(call_id)) => Settlement::Pending(call_id),
        Ok(HoldOutcome::Refused(refusal)) => Settlement::Refuse(
            refusal.reason(),
            "this call did not run: the person who asked for it did not allow it, or their allow has lapsed or was used"
                .to_owned(),
        ),
        Err(error) => {
            tracing::warn!(%error, service = %call.service, "the held-call ledger could not hold the call");
            unavailable()
        },
    }
}

fn unavailable() -> Settlement {
    Settlement::Refuse(
        "approval_unavailable",
        "the call's approval could not be checked".to_owned(),
    )
}

fn approval_settings(ctx: &AppContext) -> Option<ApprovalSettings> {
    let engine = match ctx.kernel().state().get::<ConfigWatch<GovernanceEngine>>() {
        Ok(watch) => watch.get(),
        Err(error) => {
            tracing::warn!(%error, "no governance engine, so a pending call is not held");
            return None;
        },
    };
    let settings = engine.approval_settings();
    if settings.is_none() {
        tracing::warn!(
            "the governance chain declares no require-approval timings, so a pending call is not held"
        );
    }
    settings
}
