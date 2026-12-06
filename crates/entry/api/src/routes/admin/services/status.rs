//! `GET /admin/services/status`, and the held-back block the health
//! documents carry.
//!
//! The status is the kernel's sealed services-bundle operation's report: the
//! active root, its provenance (the bundle cache's when it disagrees with the
//! boot root) and every source held back on its previous bundle.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use axum::Json;
use axum::extract::State;
use systemprompt_loader::bundle::BundleCache;
use systemprompt_runtime::AppContext;
use systemprompt_runtime::services_refresh::ServicesStatusResponse;

use super::authority;
use crate::kernel::ApiHttpError;

pub async fn status(
    State(ctx): State<AppContext>,
) -> Result<Json<ServicesStatusResponse>, ApiHttpError> {
    Ok(Json(authority(&ctx)?.status()?))
}

// JSON: `/readyz` and `/health` carry this block as an open JSON object.
pub fn held_back_block(has_sources: bool, cache: &BundleCache) -> Option<serde_json::Value> {
    if !has_sources {
        return None;
    }
    match cache.read_refusals() {
        Ok(refusals) if refusals.is_empty() => None,
        Ok(refusals) => Some(serde_json::json!({
            "serving": "held_back",
            "sources": refusals,
        })),
        Err(error) => {
            tracing::warn!(error = %error, "Held-back services sources could not be read");
            Some(serde_json::json!({
                "serving": "unknown",
                "error": "the record of held-back sources cannot be read",
            }))
        },
    }
}
