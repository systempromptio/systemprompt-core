//! A route set served through the API's enumerating mount, so a test reaches
//! its handlers behind the protection the kernel places in production: the
//! user gate, the rate limit, the set's protection layers and its step-ups.
//! The gate admits the given caller as a `user` (or, served anonymously, no
//! caller; or, through [`served_as`], the caller with its own user type for a
//! named member's set), and a request path is read relative to the set's base
//! and served as the full path, its original URI included. [`ServedDocuments`]
//! holds the context a document test's state was resolved from, and serves the
//! `files-http` document and upload route sets through it.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, OriginalUri};
use axum::http::{HeaderMap, Request};
use systemprompt_api::services::middleware::{
    A2AContextMiddleware, BodyBudget, ContextExtractor, McpContextMiddleware, MountLayers,
    ProtectionGuards, PublicContextMiddleware, RateLimitState, UserOnlyContextMiddleware,
    mount_admitted,
};
use systemprompt_api::services::server::routes::Composed;
use systemprompt_extension::admitted::{AdmittedParts, AdmittedRouteSet};
use systemprompt_extension::router::RouteSet;
use systemprompt_extension::{Admitted, StandingTag};
use systemprompt_files_entry::http::documents::{DocumentsState, documents_routes};
use systemprompt_files_entry::http::uploads::uploads_routes;
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::profile::{
    DEFAULT_MAX_ROUTE_BODY_BYTES, RateLimitsConfig, UiSessionConfig,
};
use systemprompt_models::RequestContext;
use systemprompt_models::auth::UserType;
use systemprompt_models::execution::ContextExtractionError;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, ensure_test_bootstrap, fixture_config, reservations,
};
use systemprompt_users::UserRateLimitBucketRepository;

const OWNER: &str = "files-http";

#[derive(Clone)]
struct Caller(Option<RequestContext>);

#[async_trait::async_trait]
impl ContextExtractor for Caller {
    async fn extract_from_headers(
        &self,
        _headers: &HeaderMap,
    ) -> Result<RequestContext, ContextExtractionError> {
        self.0
            .clone()
            .ok_or(ContextExtractionError::MissingAuthHeader)
    }
}

fn layers(ctx: &AppContext, caller: Option<&RequestContext>) -> MountLayers {
    let mut config = fixture_config(&ensure_test_bootstrap().database_url);
    config.rate_limits = RateLimitsConfig::disabled();
    let user = Caller(caller.cloned());
    MountLayers {
        reservations: reservations(),
        limits: RateLimitState::new(
            &config,
            Arc::new(UserRateLimitBucketRepository::new(ctx.db_pool())),
        ),
        public: PublicContextMiddleware::new(),
        user: UserOnlyContextMiddleware::new(user.clone()),
        user_ui: UserOnlyContextMiddleware::new(user.clone()),
        a2a: A2AContextMiddleware::new(user.clone(), 1024, BodyBudget::new(64 * 1024 * 1024)),
        mcp: McpContextMiddleware::new(user),
        bearer: None,
        guards: ProtectionGuards::default(),
        body_ceiling: DEFAULT_MAX_ROUTE_BODY_BYTES,
        ui_session: UiSessionConfig::default(),
    }
}

fn at_base(
    base: &'static str,
    caller: Option<RequestContext>,
    mut request: Request<Body>,
) -> Request<Body> {
    let relative = request
        .uri()
        .path_and_query()
        .map_or("/", |path| path.as_str());
    let rest = relative.strip_prefix('/').unwrap_or(relative);
    let full = if rest.is_empty() || rest.starts_with('?') {
        format!("{base}{rest}")
    } else {
        format!("{base}/{rest}")
    };
    let full: axum::http::Uri = full.parse().expect("a path under the set's base");
    *request.uri_mut() = full.clone();
    let extensions = request.extensions_mut();
    extensions.insert(OriginalUri(full));
    if let Some(caller) = caller
        && extensions.get::<RequestContext>().is_none()
    {
        extensions.insert(caller);
    }
    if extensions.get::<ConnectInfo<SocketAddr>>().is_none() {
        extensions.insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4000))));
    }
    request
}

pub fn served_set(ctx: &AppContext, set: RouteSet, caller: RequestContext) -> Router {
    served(ctx, OWNER, set, Some(caller.with_user_type(UserType::User)))
}

pub fn served_anonymously(ctx: &AppContext, set: RouteSet) -> Router {
    served(ctx, OWNER, set, None)
}

pub fn served_as(ctx: &AppContext, owner: &str, set: RouteSet, caller: RequestContext) -> Router {
    served(ctx, owner, set, Some(caller))
}

fn served(ctx: &AppContext, owner: &str, set: RouteSet, caller: Option<RequestContext>) -> Router {
    let base = set.base().path();
    let admitted = Admitted::__from_facade(AdmittedParts {
        reservations: reservations(),
        routes: vec![AdmittedRouteSet {
            owner: ExtensionId::new(owner),
            standing: StandingTag::Core,
            set,
            handles: Vec::new(),
        }],
        ..AdmittedParts::default()
    });
    let mounted = mount_admitted(
        Router::new(),
        Composed {
            admitted: &admitted,
            kernel: ctx.kernel(),
        },
        &layers(ctx, caller.as_ref()),
        &|_| true,
        &|_, router| router,
    )
    .expect("the admitted set mounts");
    Router::new()
        .fallback_service(mounted)
        .layer(axum::middleware::map_request(move |request| {
            std::future::ready(at_base(base, caller.clone(), request))
        }))
}

#[derive(Clone)]
pub struct ServedDocuments {
    pub ctx: Arc<AppContext>,
    pub state: DocumentsState,
}

impl std::ops::Deref for ServedDocuments {
    type Target = DocumentsState;

    fn deref(&self) -> &DocumentsState {
        &self.state
    }
}

impl ServedDocuments {
    pub fn documents(&self, caller: RequestContext) -> Router {
        served_set(&self.ctx, documents_routes(), caller)
    }

    pub fn uploads(&self, caller: RequestContext) -> Router {
        served_set(&self.ctx, uploads_routes(), caller)
    }

    pub fn anonymous_uploads(&self) -> Router {
        served_anonymously(&self.ctx, uploads_routes())
    }
}
