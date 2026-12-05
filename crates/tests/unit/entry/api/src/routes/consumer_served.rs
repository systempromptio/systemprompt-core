//! The managed consumer route sets served through the API's enumerating
//! mount, so a test reaches their handlers behind the protection the kernel
//! places in production: the consumer origin guard, the 1 MiB body limit, the
//! consumer evidence throttle and the consumer response contract. The state is
//! resolved through `marketplace-http`'s route scope of the given context,
//! the conferred consumer catalogue included; a context that does not confer
//! it fails here, naming the kernel values the catalogue is built from. A
//! request path is read relative to `/api/v1`.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::extract::{ConnectInfo, OriginalUri};
use axum::http::{HeaderMap, Request, Uri};
use systemprompt_api::services::middleware::{
    A2AContextMiddleware, BodyBudget, ConsumerOriginGuard, ContextExtractor, McpContextMiddleware,
    MountLayers, ProtectionGuards, PublicContextMiddleware, RateLimitState,
    UserOnlyContextMiddleware, mount_admitted,
};
use systemprompt_api::services::server::routes::Composed;
use systemprompt_extension::admitted::{AdmittedParts, AdmittedRouteSet};
use systemprompt_extension::{Admitted, StandingTag};
use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::profile::{
    DEFAULT_MAX_ROUTE_BODY_BYTES, RateLimitsConfig, UiSessionConfig,
};
use systemprompt_marketplace_entry::http::{consumer_device_routes, consumer_routes};
use systemprompt_models::RequestContext;
use systemprompt_models::execution::ContextExtractionError;
use systemprompt_models::modules::ApiPaths;
use systemprompt_runtime::AppContext;
use systemprompt_test_fixtures::{
    AppContextSeeds as _, ensure_test_bootstrap, fixture_config, reservations,
};
use systemprompt_users::UserRateLimitBucketRepository;

const OWNER: &str = "marketplace-http";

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

fn layers(ctx: &AppContext) -> MountLayers {
    let mut config = fixture_config(&ensure_test_bootstrap().database_url);
    config.rate_limits = RateLimitsConfig::disabled();
    MountLayers {
        reservations: reservations(),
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
        guards: ProtectionGuards {
            consumer_origin: Some(ConsumerOriginGuard::for_external_url(
                &ctx.config().api_external_url,
            )),
            ..ProtectionGuards::default()
        },
        body_ceiling: DEFAULT_MAX_ROUTE_BODY_BYTES,
        ui_session: UiSessionConfig::default(),
    }
}

fn under_api_v1(mut request: Request<Body>) -> Request<Body> {
    let relative = request
        .uri()
        .path_and_query()
        .map_or("/", |path| path.as_str());
    let full: Uri = format!("{}{relative}", ApiPaths::API_V1)
        .parse()
        .expect("a path under /api/v1");
    *request.uri_mut() = full.clone();
    let extensions = request.extensions_mut();
    extensions.insert(OriginalUri(full));
    if extensions.get::<ConnectInfo<SocketAddr>>().is_none() {
        extensions.insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 4000))));
    }
    request
}

pub fn served_consumer(ctx: &AppContext) -> Router {
    assert!(
        ctx.kernel().state().confers_row("consumer-catalog"),
        "the test context confers no consumer catalogue: its kernel state must provide \
         Arc<EventRouter> and Arc<dyn SecretLookup>, which feed the gateway's bridge views"
    );
    let admitted = Admitted::__from_facade(AdmittedParts {
        reservations: reservations(),
        routes: [consumer_routes(), consumer_device_routes()]
            .into_iter()
            .map(|set| AdmittedRouteSet {
                owner: ExtensionId::new(OWNER),
                standing: StandingTag::Core,
                set,
                handles: Vec::new(),
            })
            .collect(),
        ..AdmittedParts::default()
    });
    let mounted = mount_admitted(
        Router::new(),
        Composed {
            admitted: &admitted,
            kernel: ctx.kernel(),
        },
        &layers(ctx),
        &|_| true,
        &|_, router| router,
    )
    .expect("the consumer sets mount");
    Router::new()
        .fallback_service(mounted)
        .layer(axum::middleware::map_request(|request| {
            std::future::ready(under_api_v1(request))
        }))
}
