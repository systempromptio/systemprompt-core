//! The usage reads: the recall stats over a window of days, grouped as the
//! caller asks. Each calls one read of the brain service, which scopes the
//! counts to the caller unless the caller is an admin.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::extract::Query;
use axum::{Extension, Json};
use systemprompt_models::RequestContext;
use systemprompt_models::api::ApiError;
use systemprompt_models::brain::views::BrainStats;

use super::read_params::StatsParams;
use super::{BrainHttpError, OpenBrain};

const DAYS_DEFAULT: u32 = 30;
const DAYS_MAX: u32 = 365;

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
    Ok(Json(service.stats(&caller, by, days).await?))
}
