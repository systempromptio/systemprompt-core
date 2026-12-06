//! `/.well-known/systemprompt-bridge`, the unauthenticated discovery document.
//!
//! A shared bridge binary reads it to find this instance's sign-in and
//! identity routes, its branding and the hosts it serves; a phone reads its
//! `clients` section to learn which app the instance offers, the oldest
//! version it still supports and where to get it. It carries no trust
//! material and is built from configuration alone. The bridge manages no host
//! that configures itself, so `enabled_hosts` lists the hosts the bridge
//! configures only: a bridge of any version parses the document whatever the
//! instance enables. A host that configures itself learns whether it is
//! served, and which extensions are admitted for it, from its entry in the
//! separate `host_offers` section an older bridge never reads.
//!
//! `gateway-http` serves it as a route set ([`bridge_discovery_routes`]) at
//! the web root: public with the public context under its own
//! `wellknown_bridge` rate scope, in the well-known role group, reading the
//! open services view on every request.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::Method;
use axum::response::IntoResponse;
use systemprompt_extension::router::{
    ApiHttpError, BasePath, BodyLimit, RouteLimits, RouteSet, RouteSpec, WebBase,
};
use systemprompt_extension::{
    AuthzPolicy, ContextKind, FromState, MissingDependency, RateBudget, RateLimit, Resolved,
    RouteGroup,
};
use systemprompt_identifiers::HostId;
use systemprompt_manifest::services::{ServicesConfig, ServicesView};
use systemprompt_models::api::ApiError;
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::bridge::instance::{BridgeDiscovery, DISCOVERY_CONTRACT, HostOffer};
use systemprompt_models::modules::ApiPaths;

const DISCOVERY: RouteSpec = RouteSpec::new(
    AuthzPolicy::public(),
    ContextKind::Public,
    RouteLimits {
        rate: RateLimit::new("wellknown_bridge", RateBudget::PerSecond(5)),
        body: BodyLimit::Default,
    },
);

/// Router-scoped state of the bridge discovery document: the services view.
#[derive(Clone)]
pub struct BridgeDiscoveryState {
    services: ServicesView,
}

impl std::fmt::Debug for BridgeDiscoveryState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeDiscoveryState")
            .finish_non_exhaustive()
    }
}

impl FromState for BridgeDiscoveryState {
    fn from_state(r: &Resolved<'_>) -> Result<Self, MissingDependency> {
        Ok(Self { services: r.get()? })
    }
}

#[must_use]
pub fn bridge_discovery_routes() -> RouteSet {
    RouteSet::at::<BridgeDiscoveryState>(BasePath::Web(WebBase::Root), RouteGroup::WellKnown)
        .route(
            Method::GET,
            ApiPaths::WELLKNOWN_BRIDGE,
            handle_discovery,
            DISCOVERY,
        )
        .build()
}

async fn handle_discovery(
    State(state): State<BridgeDiscoveryState>,
) -> Result<impl IntoResponse, ApiHttpError> {
    discovery_document(&state.services.config())
        .map(Json)
        .ok_or_else(|| {
            ApiError::not_found("bridge discovery is not configured on this instance")
                .with_error_key("bridge_instance_not_configured")
                .into()
        })
}

#[must_use]
pub fn discovery_document(services: &ServicesConfig) -> Option<BridgeDiscovery> {
    let instance = services.gateway_config()?.bridge_instance.as_ref()?;
    Some(BridgeDiscovery {
        contract: DISCOVERY_CONTRACT.to_owned(),
        device_link_path: instance.device_link_path.clone(),
        identity_path: instance.identity_path.clone(),
        branding: instance.branding.to_branding(),
        enabled_hosts: services
            .instance_enabled_hosts()
            .into_iter()
            .filter(|host| HostKind::from_id(host).is_some())
            .collect(),
        clients: instance.clients.to_clients(),
        host_offers: host_offers(services),
    })
}

#[must_use]
pub fn host_offers(services: &ServicesConfig) -> BTreeMap<HostId, HostOffer> {
    services
        .declared_host_owned()
        .into_iter()
        .map(|host| {
            let offer = host_offer(services, &host);
            (host, offer)
        })
        .collect()
}

#[must_use]
pub fn host_offer(services: &ServicesConfig, host: &HostId) -> HostOffer {
    if !services.instance_enabled_hosts().contains(host) {
        return HostOffer::Withheld;
    }
    HostOffer::Served {
        admitted_extensions: services
            .instance_host_extensions()
            .remove(host)
            .unwrap_or_default(),
    }
}
