//! The gateway surface served the way the API server places it under `/v1`,
//! through the server's own gateway mount: every admitted gateway route with
//! its admitted protection, the role gate, the kernel's gateway verifier for
//! the principal-bound routes and the access log. Rate limits are disabled, and
//! a request without a peer address is served as from loopback. A request path
//! is read relative to `/v1`. [`served_session_mint`] serves the public session
//! mint through the enumerating mount with the given guards, at its full path,
//! behind the session middleware the server runs on every request, so the
//! mint's public context middleware finds the request's session.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::extract::{ConnectInfo, Request};
use axum::http::HeaderMap;
use systemprompt_api::routes::gateway::gateway_operations;
use systemprompt_api::services::middleware::{
    A2AContextMiddleware, BodyBudget, ContextExtractor, JwtContextExtractor, McpContextMiddleware,
    MountLayers, ProtectionGuards, PublicContextMiddleware, RateLimitState, SessionMiddleware,
    UserOnlyContextMiddleware, mount_admitted,
};
use systemprompt_api::services::server::routes::{Composed, protected_gateway};
use systemprompt_extension::admitted::{AdmittedParts, AdmittedRouteSet};
use systemprompt_extension::{Admitted, StandingTag};
use systemprompt_gateway_entry::http::sets::public_session_routes;
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::profile::{
    DEFAULT_MAX_ROUTE_BODY_BYTES, RateLimitsConfig, UiSessionConfig,
};
use systemprompt_models::RequestContext;
use systemprompt_models::execution::ContextExtractionError;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{AppContextSeeds, ensure_test_bootstrap, fixture_config};
use systemprompt_users::UserRateLimitBucketRepository;

#[derive(Clone)]
struct NoCaller;

#[async_trait::async_trait]
impl ContextExtractor for NoCaller {
    async fn extract_from_headers(
        &self,
        _headers: &HeaderMap,
    ) -> Result<RequestContext, ContextExtractionError> {
        Err(ContextExtractionError::MissingAuthHeader)
    }
}

pub(crate) fn mount_layers(
    ctx: &AppContext,
    rate_limits: RateLimitsConfig,
    guards: ProtectionGuards,
) -> MountLayers {
    let mut config = fixture_config(&ensure_test_bootstrap().database_url);
    config.rate_limits = rate_limits;
    MountLayers {
        reservations: ctx.admitted().reservations(),
        limits: RateLimitState::new(
            &config,
            Arc::new(UserRateLimitBucketRepository::new(ctx.db_pool())),
        ),
        public: PublicContextMiddleware::new(),
        user: UserOnlyContextMiddleware::new(NoCaller),
        user_ui: UserOnlyContextMiddleware::new(NoCaller),
        a2a: A2AContextMiddleware::new(NoCaller, 1024, BodyBudget::new(64 * 1024 * 1024)),
        mcp: McpContextMiddleware::new(NoCaller),
        bearer: None,
        guards,
        body_ceiling: DEFAULT_MAX_ROUTE_BODY_BYTES,
        ui_session: UiSessionConfig::default(),
    }
}

pub(crate) async fn with_peer(mut request: Request) -> Request {
    if request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_none()
    {
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4000))));
    }
    request
}

pub fn served_gateway_with(ctx: &AppContext, admitted: &Admitted) -> anyhow::Result<Router> {
    let gateway = gateway_operations(ctx.kernel()).ok_or_else(|| {
        anyhow::anyhow!("the gateway member is not admitted; no gateway route is built")
    })?;
    let mut layers = mount_layers(
        ctx,
        RateLimitsConfig::disabled(),
        ProtectionGuards::from_context(ctx)?,
    );
    layers.bearer = Some(Arc::new(JwtContextExtractor::from_kernel(
        ctx.kernel().state(),
    )?));
    let surface = protected_gateway(
        Composed {
            admitted,
            kernel: ctx.kernel(),
        },
        &layers,
        &gateway,
    )?;
    Ok(surface.layer(axum::middleware::map_request(with_peer)))
}

pub fn served_gateway(ctx: &AppContext) -> anyhow::Result<Router> {
    served_gateway_with(ctx, ctx.admitted())
}

pub(crate) fn served_session_mint(ctx: &AppContext, guards: ProtectionGuards) -> Router {
    let admitted = Admitted::__from_facade(AdmittedParts {
        reservations: ctx.admitted().reservations(),
        routes: vec![AdmittedRouteSet {
            owner: ExtensionId::new("gateway-http"),
            standing: StandingTag::Core,
            set: public_session_routes(),
            handles: Vec::new(),
        }],
        ..AdmittedParts::default()
    });
    mount_admitted(
        Router::new(),
        Composed {
            admitted: &admitted,
            kernel: ctx.kernel(),
        },
        &mount_layers(ctx, RateLimitsConfig::disabled(), guards),
        &|_| true,
        &|_, router| router,
    )
    .expect("the session mint mounts")
    .layer(axum::middleware::from_fn({
        let session = SessionMiddleware::new(ctx).expect("the session middleware builds");
        move |request, next| {
            let session = session.clone();
            async move { session.handle(request, next).await }
        }
    }))
    .layer(axum::middleware::map_request(with_peer))
}
