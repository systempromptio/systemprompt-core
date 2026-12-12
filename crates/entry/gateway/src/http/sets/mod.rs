//! The route sets `gateway-http` contributes and the state each one reads.
//!
//! Its gateway declarations sit at the own-prefixes claim, each route under a
//! built-in gateway prefix the member holds and each declaration mounted only
//! while the `gateway` member provides the gateway operations:
//!
//! - [`traffic_routes`]: the inference proxy (`/messages`, `/responses`,
//!   `/chat/completions`, `/messages/count_tokens`) and the relayed page fetch
//!   (`/fetch`). Handler-verified.
//! - [`catalogue_routes`]: the model catalogue (`/models`, `/`).
//!   Handler-verified: open to a caller with no credential unless the profile
//!   closes it ([`CatalogAccess`]).
//! - [`bridge_routes`]: the bridge routes that read the bridge bearer in their
//!   handlers. Handler-verified.
//! - `otel_routes`: the credential-gated `/otel` ingest, mounted only in a
//!   server built with the `otel` feature. Handler-verified.
//! - [`principal_bound_routes`]: `/me/provider-credentials` and
//!   `/bridge/profile`, placed behind the kernel's gateway verifier, which
//!   attaches the caller's
//!   [`GatewayPrincipal`](systemprompt_extension::router::GatewayPrincipal)
//!   before the handler runs.
//! - [`release_routes`]: the bridge and harness release feeds and downloads,
//!   handler-verified, under their own shared rate scope so an anonymous
//!   download never draws on inference traffic's budget.
//!
//! All but the release routes draw one shared rate scope
//! with the bearer window. [`public_session_routes`] is the API-key session
//! mint at the public gateway base, behind the gateway role gate under the
//! public OAuth rate scope.
//!
//! A host that seeds no bridge views builds no bridge state: the bridge and
//! release handlers then answer `404`, as does `/me/provider-credentials`
//! while the `ai` member confers no personal credential view.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

mod bridge;
#[cfg(feature = "otel")]
mod otel;
#[cfg(not(feature = "otel"))]
mod otel {
    use systemprompt_extension::Contributions;

    pub(crate) const fn contribute(_c: &mut Contributions<'_>) {}
}
mod principal;
mod release;

use std::sync::Arc;

use axum::extract::{Query, Request, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use systemprompt_extension::router::{
    ApiBase, ApiHttpError, BasePath, BodyLimit, GatewayPath, RouteCondition, RouteLimits, RouteSet,
    RouteSpec,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, HandlerVerifier, MissingDependency, ProtectionLayer,
    RateBudget, RateLimit, Resolved, RouteGroup, SharedRateScope,
};
use systemprompt_gateway::GatewayHostHandles;
use systemprompt_gateway::protocol::inbound::anthropic_messages::AnthropicMessagesInbound;
use systemprompt_gateway::protocol::inbound::openai_chat::OpenAiChatInbound;
use systemprompt_gateway::protocol::inbound::openai_responses::OpenAiResponsesInbound;
use systemprompt_models::ApiPaths;

pub use self::bridge::{BridgeHttpState, bridge_routes};
pub(crate) use self::otel::contribute as contribute_otel;
#[cfg(feature = "otel")]
pub use self::otel::otel_routes;
pub use self::principal::{PrincipalBoundState, principal_bound_routes};
pub use self::release::{ReleaseState, release_routes};
use crate::http::bridge::BridgeRouteState;
use crate::http::catalog_access::CatalogAccess;
use crate::http::models::{ListQuery, ModelsState};
use crate::http::sessions::{SessionsState, create_session};
use crate::http::state::{GatewayHttpRepositories, GatewayHttpState};
use crate::http::{bridge_state, count_tokens, fetch, messages, models, unbuilt};

const GATEWAY_CREDENTIAL: AuthzPolicy =
    AuthzPolicy::handler_verified(HandlerVerifier::GatewayCredential);

const TRAFFIC: RouteSpec = RouteSpec::new(
    GATEWAY_CREDENTIAL,
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::GatewayTraffic).with_bearer_window(),
        body: BodyLimit::Default,
    },
);

const RELEASE: RouteSpec = RouteSpec::new(
    GATEWAY_CREDENTIAL,
    ContextKind::HandlerResolved,
    RouteLimits {
        rate: RateLimit::shared(SharedRateScope::BridgeRelease).with_bearer_window(),
        body: BodyLimit::Default,
    },
);

const PUBLIC_SESSION: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("oauth_public", RateBudget::OauthPublic),
        body: BodyLimit::Default,
    },
);

fn absent() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

fn resolved_bridge(r: &Resolved<'_>) -> Result<Option<BridgeRouteState>, MissingDependency> {
    let own = r.get::<Arc<GatewayHttpRepositories>>()?;
    let host = r.get::<Arc<GatewayHostHandles>>()?;
    bridge_state(r, &own, &host).map_err(|e| unbuilt::<BridgeRouteState>(&e))
}

impl FromState for ModelsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let host = r.get::<Arc<GatewayHostHandles>>()?;
        let own = r.get::<Arc<GatewayHttpRepositories>>()?;
        Ok(Self {
            services: host.services.clone(),
            settings: resolved_bridge(r)?.map(|bridge| bridge.settings),
            access: CatalogAccess {
                open: own.anonymous_access.model_catalog,
                authenticator: r.get()?,
                api_keys: own.api_keys.clone(),
            },
        })
    }
}

impl FromState for SessionsState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let host = r.get::<Arc<GatewayHostHandles>>()?;
        Ok(Self {
            mint: r.get()?,
            analytics: Arc::clone(&host.analytics),
            settings: resolved_bridge(r)?.map(|bridge| bridge.settings),
        })
    }
}

fn at(path: &'static str) -> &'static str {
    ApiPaths::gateway_relative(path)
}

#[must_use]
pub fn traffic_routes() -> RouteSet {
    RouteSet::gateway::<GatewayHttpState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .when(RouteCondition::GatewayOperations)
        .route(
            Method::POST,
            "/messages",
            |State(state): State<GatewayHttpState>, request: Request| async move {
                messages::handle(Arc::new(AnthropicMessagesInbound), state, request).await
            },
            TRAFFIC,
        )
        .route(
            Method::POST,
            "/responses",
            |State(state): State<GatewayHttpState>, request: Request| async move {
                messages::handle(Arc::new(OpenAiResponsesInbound), state, request).await
            },
            TRAFFIC,
        )
        .route(
            Method::POST,
            "/chat/completions",
            |State(state): State<GatewayHttpState>, request: Request| async move {
                messages::handle(Arc::new(OpenAiChatInbound), state, request).await
            },
            TRAFFIC,
        )
        .route(
            Method::POST,
            "/messages/count_tokens",
            |State(state): State<GatewayHttpState>, request: Request| async move {
                count_tokens::handle(state, request).await
            },
            TRAFFIC,
        )
        .route(
            Method::POST,
            at(ApiPaths::GATEWAY_FETCH),
            |State(state): State<GatewayHttpState>, request: Request| async move {
                fetch::handle(state, request).await
            },
            TRAFFIC,
        )
        .build()
}

#[must_use]
pub fn catalogue_routes() -> RouteSet {
    RouteSet::gateway::<ModelsState>(GatewayPath::OwnPrefixes, RouteGroup::Gateway)
        .when(RouteCondition::GatewayOperations)
        .route(
            Method::GET,
            "/models",
            |State(state): State<ModelsState>, headers: HeaderMap, query: Query<ListQuery>| async move {
                state.access.admit(&headers).await?;
                models::list(&state, &headers, query)
            },
            TRAFFIC,
        )
        .route(
            Method::GET,
            "/",
            |State(state): State<ModelsState>, headers: HeaderMap| async move {
                state.access.admit(&headers).await?;
                Ok::<_, ApiHttpError>(models::root())
            },
            TRAFFIC,
        )
        .build()
}

#[must_use]
pub fn public_session_routes() -> RouteSet {
    RouteSet::at::<SessionsState>(BasePath::Api(ApiBase::GatewayPublic), RouteGroup::Gateway)
        .layer(ProtectionLayer::GatewayRoleGate)
        .when(RouteCondition::GatewayOperations)
        .route(
            Method::POST,
            "/sessions",
            |State(state): State<SessionsState>, request: Request| async move {
                create_session(state, request).await
            },
            PUBLIC_SESSION,
        )
        .build()
}
