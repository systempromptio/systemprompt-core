//! The services-tree sync routes: the file manifest and download handlers
//! `systemprompt cloud backup` pulls agent, skill, content and config
//! definitions through.
//!
//! [`sync_routes`] is the route set the `cloud` member contributes at
//! `/api/v1/sync`: service callers only, a user request context, no rate
//! limit and the default body limit, in the content-and-misc role group. The
//! base is the member's reserved prefix. The route state is the services root
//! the kernel's `AppPaths` names, a plain path.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::http::Method;
use axum::routing::get;
use systemprompt_config::paths::AppPaths;
use systemprompt_extension::router::{
    ApiBase, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateLimit, Resolved, RouteGroup,
};
use systemprompt_models::auth::UserType;

mod archive;
mod files;
mod types;

/// Router-scoped state of the sync routes: the services root.
#[derive(Debug, Clone)]
pub struct SyncState {
    services_root: PathBuf,
}

impl FromState for SyncState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let paths = r.get::<Arc<AppPaths>>()?;
        Ok(Self {
            services_root: paths.system().services().to_path_buf(),
        })
    }
}

const SYNC: RouteSpec = RouteSpec::new(
    AuthzPolicy::restricted_to(&[UserType::Service]),
    ContextKind::User,
    RouteLimits {
        rate: RateLimit::unthrottled(),
        body: BodyLimit::Default,
    },
);

#[must_use]
pub fn sync_routes() -> RouteSet {
    RouteSet::at::<SyncState>(BasePath::Api(ApiBase::Sync), RouteGroup::ContentAndMisc)
        .route(Method::GET, "/files", files::download, SYNC)
        .route(Method::GET, "/files/manifest", files::manifest, SYNC)
        .build()
}

pub fn router(state: SyncState) -> Router {
    Router::new()
        .route("/files", get(files::download))
        .route("/files/manifest", get(files::manifest))
        .with_state(state)
}

impl SyncState {
    #[must_use]
    pub const fn new(services_root: PathBuf) -> Self {
        Self { services_root }
    }
}
