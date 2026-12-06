//! `GET /api/v1/admin/services/status` and
//! `POST /api/v1/admin/services/refresh`.
//!
//! The status answers "what tree is this instance actually serving, and why",
//! including the failure text when the instance fell back to a cached or baked
//! tree, and names every source held back on its previous bundle. The refresh
//! re-runs the boot-time resolution against the configured sources,
//! recomposes, and when the composition changed projects it into the authz
//! tables and the inventory in-process; `restart=true` asks the authority to
//! restart the process when the composition changed. Its reply carries the
//! provenance of what it resolved and the sources it held back.
//!
//! Both run through the kernel's sealed [`ServicesRefreshAuthority`], whose
//! one single-flight lock refuses a second concurrent refresh with `409`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::sync::Arc;

use axum::Json;
use axum::extract::{Extension, Query, State};
use axum::http::Method;
use serde::Deserialize;
use systemprompt_extension::router::{
    ApiBase, ApiHttpError, BasePath, IntoApiError, RouteCondition, RouteSet,
};
use systemprompt_extension::{FromState, MissingDependency, Resolved, RouteGroup};
use systemprompt_models::RequestContext;
use systemprompt_runtime::services_refresh::{
    RestartOnChange, ServicesRefreshAuthority, ServicesRefreshError, ServicesRefreshResponse,
    ServicesStatusResponse,
};

use super::ADMIN;

/// Router-scoped state of the services routes: the conferred authority.
#[derive(Debug, Clone)]
pub struct AdminServicesState {
    authority: Arc<ServicesRefreshAuthority>,
}

impl FromState for AdminServicesState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self {
            authority: r.get::<Arc<ServicesRefreshAuthority>>()?,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct RefreshQuery {
    #[serde(default)]
    pub restart: bool,
}

#[must_use]
pub fn services_routes() -> RouteSet {
    RouteSet::at::<AdminServicesState>(
        BasePath::Api(ApiBase::AdminServices),
        RouteGroup::ContentAndMisc,
    )
    .when(RouteCondition::TokenRevocations)
    .route(Method::GET, "/status", status, ADMIN)
    .route(Method::POST, "/refresh", refresh, ADMIN)
    .build()
}

fn refused(error: ServicesRefreshError) -> ApiHttpError {
    ApiHttpError::from(error.into_api_error())
}

async fn status(
    State(state): State<AdminServicesState>,
) -> Result<Json<ServicesStatusResponse>, ApiHttpError> {
    state.authority.status().map(Json).map_err(refused)
}

async fn refresh(
    State(state): State<AdminServicesState>,
    Extension(req_ctx): Extension<RequestContext>,
    Query(query): Query<RefreshQuery>,
) -> Result<Json<ServicesRefreshResponse>, ApiHttpError> {
    let restart = if query.restart {
        RestartOnChange::Requested
    } else {
        RestartOnChange::Never
    };
    state
        .authority
        .refresh(req_ctx.user_id(), restart)
        .await
        .map(Json)
        .map_err(refused)
}
