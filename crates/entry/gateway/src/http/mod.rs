//! The `gateway-http` handlers and the surface that builds them.
//!
//! [`GatewayHttpSurface`] implements
//! [`GatewaySurface`] (the contract `systemprompt-extension` defines): from the
//! route-scoped state of `gateway-http` it builds the inference proxy
//! (`/messages`, `/responses`, `/chat/completions`, each bound to an
//! [`InboundAdapter`]), `/messages/count_tokens` and, with the `otel`
//! feature, the credential-gated `/otel` ingest, and — while the `ai` member
//! provides the personal credential view conferred on `gateway-http` — the
//! caller's `/me/provider-credentials` routes (absent, so a confined 404,
//! when it does not), which it returns principal-bound: the API mount places
//! them behind the kernel's gateway verifier and wraps everything in the
//! gateway layering; nothing here verifies a principal, limits, confines or
//! logs access. It also hands the mount the caller purpose its API keys bind,
//! which the mount's role gate reads over the whole surface.
//!
//! The bridge routes ([`bridge`]: profile, manifest, plugin files, device
//! enrolment, host preferences, usage, heartbeat, event stream, release feed),
//! `/models` and `/` join the traffic; the bridge profile is principal-bound;
//! the API-key session mint ([`sessions`]) is its own part for the public
//! gateway base.
//!
//! The gateway repositories are built per mount from the route-scoped state
//! ([`gateway_repositories`]), with the at-rest material conferred on
//! `gateway-http` and the [`GatewayHostHandles`] the member built from the
//! host seeds in its own sealed provide.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bridge;
pub mod count_tokens;
pub mod messages;
pub mod models;
#[cfg(feature = "otel")]
pub mod otel;
#[cfg(not(feature = "otel"))]
mod otel {
    pub(super) const fn routes(
        router: axum::Router,
        _state: &super::state::GatewayHttpState,
    ) -> axum::Router {
        router
    }
}
pub mod provider_credentials;
pub mod sessions;
pub mod state;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use systemprompt_database::DbPool;
use systemprompt_extension::bridge_catalog::DynBridgeCatalogSource;
use systemprompt_extension::router::{
    DynConsumerCatalog, DynGatewayKeyPurposes, GatewayRouteState, GatewaySurface,
    GatewaySurfaceError, GatewaySurfaceRoutes,
};
use systemprompt_extension::{ProvideError, Resolved};
use systemprompt_gateway::protocol::inbound::InboundAdapter;
use systemprompt_gateway::protocol::inbound::anthropic_messages::AnthropicMessagesInbound;
use systemprompt_gateway::protocol::inbound::openai_chat::OpenAiChatInbound;
use systemprompt_gateway::protocol::inbound::openai_responses::OpenAiResponsesInbound;
use systemprompt_gateway::surface::repositories::gateway_repositories;
use systemprompt_gateway::{GatewayEngines, GatewayHostHandles};
use systemprompt_traits::{DynContextMaterializer, DynGatewaySessionMint};

use self::bridge::BridgeRouteState;
use self::state::{GatewayHttpRepositories, GatewayHttpState};
use systemprompt_gateway::surface::views::{
    BridgeEventStream, BridgeReleaseSource, GatewayManifestSigner, GatewaySettingsView,
};

/// The `gateway-http` member's [`GatewaySurface`].
#[derive(Debug, Clone, Copy, Default)]
pub struct GatewayHttpSurface;

impl GatewaySurface for GatewayHttpSurface {
    fn build(
        &self,
        state: GatewayRouteState<'_>,
    ) -> Result<GatewaySurfaceRoutes, GatewaySurfaceError> {
        let GatewayRouteState { resolved } = state;
        let own = resolved.get::<Arc<GatewayHttpRepositories>>()?;
        let host: Arc<GatewayHostHandles> = resolved.get()?;
        let host = GatewayHostHandles::clone(&host);
        let db = resolved.get::<DbPool>()?;
        let contexts = resolved.optional::<DynContextMaterializer>();
        let repos = gateway_repositories(&resolved, &host, contexts, &db)?;
        let credentials = resolved.optional::<Arc<systemprompt_ai::PersonalProviderCredentials>>();
        let bridge = bridge_state(&resolved, &own, &host)?;
        let session_mint = resolved.get::<DynGatewaySessionMint>()?;
        let key_purposes: DynGatewayKeyPurposes = Arc::new(own.api_keys.clone());
        let state = GatewayHttpState {
            authenticator: resolved.get()?,
            api_keys: own.api_keys.clone(),
            session_mint: Arc::clone(&session_mint),
            repos: Arc::new(repos),
            engines: resolved.get::<Arc<GatewayEngines>>()?,
            host,
            db,
        };
        let bridge_routes = bridge.as_ref().map_or_else(Router::new, bridge::routes);
        let bridge_release = match &bridge {
            Some(bridge) => bridge::release_routes(bridge)
                .map_err(|e| GatewaySurfaceError::ReleaseFeed(Box::new(e)))?,
            None => Router::new(),
        };
        let models_state = models::ModelsState {
            services: state.host.services.clone(),
            settings: bridge.as_ref().map(|bridge| Arc::clone(&bridge.settings)),
        };
        let traffic = routes(&state)
            .merge(bridge_routes)
            .route(
                "/models",
                get(move |headers, query| {
                    let state = models_state.clone();
                    async move { models::list(&state, &headers, query) }
                }),
            )
            .route("/", get(models::root));
        let analytics = Arc::clone(&state.host.analytics);
        let credential_routes = credentials.map_or_else(Router::new, |credentials| {
            provider_credentials::routes(&provider_credentials::ProviderCredentialsState {
                gateway: state,
                credentials,
            })
        });
        let credential_routes = match &bridge {
            Some(bridge) => credential_routes.merge(bridge::principal_bound(bridge)),
            None => credential_routes,
        };
        Ok(GatewaySurfaceRoutes {
            traffic,
            principal_bound: credential_routes,
            bridge_release,
            key_purposes: Some(key_purposes),
            public_sessions: sessions::public_router(sessions::SessionsState {
                mint: session_mint,
                analytics,
                settings: bridge.map(|bridge| bridge.settings),
            }),
        })
    }
}

pub fn consumer_catalog(r: &Resolved<'_>) -> Result<DynConsumerCatalog, ProvideError> {
    let (Some(own), Some(host), Some(_engines)) = (
        r.optional::<Arc<GatewayHttpRepositories>>(),
        r.optional::<Arc<GatewayHostHandles>>(),
        r.optional::<Arc<GatewayEngines>>(),
    ) else {
        return Err(ProvideError::Withheld);
    };
    match bridge_state(r, &own, &host) {
        Ok(Some(bridge)) => Ok(bridge::consumer_catalog(&bridge)),
        Ok(None) => Err(ProvideError::Withheld),
        Err(error) => {
            tracing::warn!(error = %error, "consumer catalogue withheld");
            Err(ProvideError::Withheld)
        },
    }
}

fn bridge_state(
    resolved: &Resolved<'_>,
    own: &GatewayHttpRepositories,
    host: &GatewayHostHandles,
) -> Result<Option<BridgeRouteState>, GatewaySurfaceError> {
    let (Some(signer), Some(releases), Some(settings), Some(events)) = (
        resolved.get::<Option<Arc<GatewayManifestSigner>>>()?,
        resolved.get::<Option<Arc<BridgeReleaseSource>>>()?,
        resolved.get::<Option<Arc<GatewaySettingsView>>>()?,
        resolved.get::<Option<Arc<BridgeEventStream>>>()?,
    ) else {
        tracing::info!("this host seeds no bridge views; no bridge route is built");
        return Ok(None);
    };
    let Some(catalog) = resolved.optional::<DynBridgeCatalogSource>() else {
        tracing::info!(
            reason = "managed_resources_member_not_admitted",
            "no bridge catalogue source; no bridge route is built"
        );
        return Ok(None);
    };
    let personal_credentials = resolved
        .optional::<Arc<systemprompt_ai::PersonalProviderCredentials>>()
        .map(
            |credentials| -> systemprompt_extension::router::DynPersonalCredentialNames {
                credentials
            },
        );
    Ok(Some(BridgeRouteState {
        authenticator: resolved.get()?,
        repos: own.bridge.clone(),
        catalog,
        signer,
        releases,
        settings,
        events,
        subjects: resolved.get()?,
        personal_credentials,
        device_sessions: resolved
            .optional::<Arc<systemprompt_manifest::profile::DeviceSessionsProfile>>()
            .is_some_and(|operator| operator.admit),
        host: host.clone(),
    }))
}

fn routes(state: &GatewayHttpState) -> Router {
    let router = Router::new()
        .route(
            "/messages",
            inference(state, Arc::new(AnthropicMessagesInbound)),
        )
        .route(
            "/responses",
            inference(state, Arc::new(OpenAiResponsesInbound)),
        )
        .route(
            "/chat/completions",
            inference(state, Arc::new(OpenAiChatInbound)),
        )
        .route("/messages/count_tokens", token_count(state));
    otel::routes(router, state)
}

fn token_count(state: &GatewayHttpState) -> axum::routing::MethodRouter {
    let state = state.clone();
    post(move |request| {
        let state = state.clone();
        async move { count_tokens::handle(state, request).await }
    })
}

fn inference(
    state: &GatewayHttpState,
    inbound: Arc<dyn InboundAdapter>,
) -> axum::routing::MethodRouter {
    let state = state.clone();
    post(move |request| {
        let state = state.clone();
        let inbound = Arc::clone(&inbound);
        async move { messages::handle(inbound, state, request).await }
    })
}
