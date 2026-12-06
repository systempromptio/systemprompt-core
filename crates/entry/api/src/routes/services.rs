//! The services bundle as the server's own surfaces read it.
//!
//! [`ServicesRefresh`] is the in-process handle an extension router receives
//! as an axum extension (see `extension_mount`), so a console that has
//! authorised a caller by its own rule — a marketplace participant syncing
//! their own kit, say — runs the same refresh the `scheduler` member's admin
//! route runs without minting an admin token. Both go through the kernel's
//! sealed
//! [`ServicesRefreshAuthority`](systemprompt_runtime::services_refresh::ServicesRefreshAuthority)
//! and so its one lock. The handle never restarts the process: an extension
//! router is authorised by `AuthzPolicy::user()`, so the restart stays on the
//! admin route alone. [`held_back_block`] is the block `/readyz` and
//! `/health` carry when a source is held back on its previous bundle.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use systemprompt_extension::MissingDependency;
use systemprompt_identifiers::UserId;
use systemprompt_loader::bundle::BundleCache;
use systemprompt_runtime::AppContext;
use systemprompt_runtime::services_refresh::{
    RestartOnChange, ServicesRefreshAuthority, ServicesRefreshResponse,
};

use crate::kernel::ApiHttpError;

/// In-process handle to the services refresh, without restart.
#[derive(Debug, Clone)]
pub struct ServicesRefresh {
    authority: Arc<ServicesRefreshAuthority>,
}

impl ServicesRefresh {
    pub fn new(ctx: &AppContext) -> Result<Self, MissingDependency> {
        Ok(Self {
            authority: Arc::clone(
                ctx.kernel()
                    .state()
                    .get::<Arc<ServicesRefreshAuthority>>()?,
            ),
        })
    }

    pub async fn run(&self, actor: &UserId) -> Result<ServicesRefreshResponse, ApiHttpError> {
        Ok(self
            .authority
            .refresh(actor, RestartOnChange::Never)
            .await?)
    }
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
