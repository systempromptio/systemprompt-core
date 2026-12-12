//! The `gateway-http` handlers and the route sets that serve them.
//!
//! [`sets`] declares every route the member contributes: the inference
//! proxy (`/messages`, `/responses`, `/chat/completions`, each bound to an
//! [`InboundAdapter`](systemprompt_gateway::protocol::inbound::InboundAdapter)),
//! `/messages/count_tokens`, the page fetch the instance makes for a
//! sandboxed caller (`/fetch`, [`fetch`]), the model catalogue, with the `otel`
//! feature the credential-gated `/otel` ingest, the caller's
//! `/me/provider-credentials` routes, the bridge routes ([`bridge`]: profile,
//! manifest, plugin files, device enrolment, host preferences, usage,
//! heartbeat, event stream, release feeds) and the API-key session mint
//! ([`sessions`]) at the public gateway base, and the bridge discovery
//! document at `/.well-known/systemprompt-bridge` ([`wellknown_bridge`]). The
//! API mount places them: the
//! rate scopes, the role gate, the kernel's gateway verifier for the
//! principal-bound routes and the access log are the kernel's.
//!
//! Each set's state is resolved from the route-scoped state of
//! `gateway-http`. The gateway repositories are built from it
//! ([`gateway_repositories`]), with the at-rest material conferred on
//! `gateway-http` and the [`GatewayHostHandles`] the member built from the
//! host seeds in its own sealed provide.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod bridge;
pub mod catalog_access;
pub mod count_tokens;
pub mod fetch;
pub mod messages;
pub mod models;
#[cfg(feature = "otel")]
pub mod otel;
pub mod provider_credentials;
pub mod sessions;
pub mod sets;
pub mod state;
pub mod wellknown_bridge;

use std::sync::Arc;

use systemprompt_database::DbPool;
use systemprompt_extension::bridge_catalog::DynBridgeCatalogSource;
use systemprompt_extension::router::{DynAgentCatalog, DynConsumerCatalog, GatewaySurfaceError};
use systemprompt_extension::{FromState, MissingDependency, ProvideError, Resolved};
use systemprompt_gateway::surface::repositories::gateway_repositories;
use systemprompt_gateway::surface::views::{
    BridgeEventStream, BridgeReleaseSource, GatewayManifestSigner, GatewaySettingsView,
};
use systemprompt_gateway::{GatewayEngines, GatewayHostHandles};
use systemprompt_traits::DynContextMaterializer;

use self::bridge::BridgeRouteState;
use self::state::{GatewayHttpRepositories, GatewayHttpState};

fn unbuilt<T: 'static>(error: &GatewaySurfaceError) -> MissingDependency {
    match error {
        GatewaySurfaceError::Resolve(missing) => *missing,
        GatewaySurfaceError::Journal(_) => {
            tracing::error!(error = %error, "a gateway route state does not build");
            MissingDependency::of::<T>()
        },
    }
}

impl FromState for GatewayHttpState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        let own = r.get::<Arc<GatewayHttpRepositories>>()?;
        let host = r.get::<Arc<GatewayHostHandles>>()?.as_ref().clone();
        let db = r.get::<DbPool>()?;
        let repos = gateway_repositories(r, &host, r.optional::<DynContextMaterializer>(), &db)
            .map_err(|e| unbuilt::<systemprompt_gateway::GatewayRepositories>(&e))?;
        Ok(Self {
            authenticator: r.get()?,
            api_keys: own.api_keys.clone(),
            session_mint: r.get()?,
            repos: Arc::new(repos),
            engines: r.get::<Arc<GatewayEngines>>()?,
            host,
            db,
        })
    }
}

pub fn consumer_catalog(r: &Resolved<'_>) -> Result<DynConsumerCatalog, ProvideError> {
    resolved_bridge_state(r).map(|bridge| bridge::consumer_catalog(&bridge))
}

pub fn agent_catalog(r: &Resolved<'_>) -> Result<DynAgentCatalog, ProvideError> {
    resolved_bridge_state(r).map(|bridge| bridge::agent_catalog(&bridge))
}

fn resolved_bridge_state(r: &Resolved<'_>) -> Result<BridgeRouteState, ProvideError> {
    let (Some(own), Some(host), Some(_engines)) = (
        r.optional::<Arc<GatewayHttpRepositories>>(),
        r.optional::<Arc<GatewayHostHandles>>(),
        r.optional::<Arc<GatewayEngines>>(),
    ) else {
        return Err(ProvideError::Withheld);
    };
    match bridge_state(r, &own, &host) {
        Ok(Some(bridge)) => Ok(bridge),
        Ok(None) => Err(ProvideError::Withheld),
        Err(error) => {
            tracing::warn!(error = %error, "bridge catalogue withheld");
            Err(ProvideError::Withheld)
        },
    }
}

pub(crate) fn bridge_state(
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
