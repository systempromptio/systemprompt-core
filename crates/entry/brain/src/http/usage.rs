//! The usage reads: the recall stats over a window of days, grouped as the
//! caller asks and scoped to the caller unless the caller is an admin, and
//! where facts come from over a window of weeks. Each calls one read of the
//! brain service.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::Query;
use axum::{Extension, Json};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_models::brain::views::{BrainSources, BrainStats};

use super::read_params::{SourcesParams, StatsParams};
use super::{BrainHttpError, OpenBrain};

const DAYS_DEFAULT: u32 = 30;
const DAYS_MAX: u32 = 365;
const WEEKS_DEFAULT: u32 = 8;
const WEEKS_MAX: u32 = 52;

fn invalid(message: &str) -> BrainHttpError {
    ApiError::validation_error(message, Vec::new())
        .with_error_key("invalid_params")
        .into()
}

pub(super) async fn stats(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<StatsParams>,
) -> Result<Json<BrainStats>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let days = params.days.unwrap_or(DAYS_DEFAULT);
    if !(1..=DAYS_MAX).contains(&days) {
        return Err(invalid("days must be between 1 and 365"));
    }
    let by = params.by.unwrap_or_default();
    if let Some(then) = params.then {
        if !by.pairs_with(then) {
            return Err(invalid(
                "then must be kind or topic, under by principal or agent",
            ));
        }
    }
    Ok(Json(service.stats(&caller, by, params.then, days).await?))
}

pub(super) async fn sources(
    state: OpenBrain,
    Extension(req_ctx): Extension<RequestContext>,
    Query(params): Query<SourcesParams>,
) -> Result<Json<BrainSources>, BrainHttpError> {
    let (service, caller) = state.open(&req_ctx)?;
    let weeks = params.weeks.unwrap_or(WEEKS_DEFAULT);
    if !(1..=WEEKS_MAX).contains(&weeks) {
        return Err(invalid("weeks must be between 1 and 52"));
    }
    Ok(Json(service.sources(&caller, weeks).await?))
}
