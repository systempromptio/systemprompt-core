//! `POST /admin/services/refresh`.
//!
//! The handler runs the kernel's sealed services-bundle operation for the
//! authenticated admin; `restart=true` asks it to restart the process when
//! the composition changed. [`ServicesRefresh`] is the in-process handle an
//! extension router receives as an axum extension (see `extension_mount`), so
//! a console that has authorised a caller by its own rule — a marketplace
//! participant syncing their own kit, say — runs the same refresh the admin
//! route runs without minting an admin token. Both go through the one
//! operation and so the one lock. The handle never restarts the process: an
//! extension router is authorised by `AuthzPolicy::user()`, so the restart
//! stays on the admin route alone.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Query, State};
use serde::Deserialize;
use systemprompt_extension::MissingDependency;
use systemprompt_identifiers::UserId;
use systemprompt_models::RequestContext;
use systemprompt_runtime::AppContext;
use systemprompt_runtime::services_refresh::{
    RestartOnChange, ServicesRefreshAuthority, ServicesRefreshResponse,
};

use super::authority;
use crate::kernel::ApiHttpError;

/// In-process handle to the services refresh, without restart.
#[derive(Debug, Clone)]
pub struct ServicesRefresh {
    authority: Arc<ServicesRefreshAuthority>,
}

impl ServicesRefresh {
    pub fn new(ctx: &AppContext) -> Result<Self, MissingDependency> {
        Ok(Self {
            authority: Arc::clone(authority(ctx)?),
        })
    }

    pub async fn run(&self, actor: &UserId) -> Result<ServicesRefreshResponse, ApiHttpError> {
        Ok(self
            .authority
            .refresh(actor, RestartOnChange::Never)
            .await?)
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct RefreshQuery {
    #[serde(default)]
    pub restart: bool,
}

pub async fn refresh(
    State(ctx): State<AppContext>,
    Extension(req_ctx): Extension<RequestContext>,
    Query(query): Query<RefreshQuery>,
) -> Result<Json<ServicesRefreshResponse>, ApiHttpError> {
    let restart = if query.restart {
        RestartOnChange::Requested
    } else {
        RestartOnChange::Never
    };
    Ok(Json(
        authority(&ctx)?.refresh(req_ctx.user_id(), restart).await?,
    ))
}
