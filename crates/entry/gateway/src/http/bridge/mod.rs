//! The bridge routes `gateway-http` serves: profile, manifest, plugin files,
//! device enrolment, host preferences, usage, heartbeat, the live event
//! stream and the bridge and harness release feeds.
//!
//! [`BridgeRouteState`] is built once per mount from the `gateway-http` route
//! state. It holds the request authenticator (every handler verifies the
//! bridge bearer through it), the narrow views the `gateway` member confers on
//! `gateway-http` ([`systemprompt_gateway::surface::views`]), the
//! repositories the member builds in its own provide, the marketplace state
//! the `managed_resources` member provides, and the host handles the API mount
//! passes. Nothing in it is the application context. The handlers verify
//! their own callers; the route sets that serve them are in
//! [`super::sets`], and the API mount owns the rate limit, the role gate and
//! the access log around them.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

pub mod admission;
pub mod admitted_models;
pub mod data;
pub mod device;
pub mod error;
pub mod heartbeat;
pub mod manifest;
pub mod plugin_archive;
pub mod plugin_file;
pub mod profile;
pub mod profile_usage;
pub mod release;
pub mod resolved;
pub mod stream;
pub mod whoami;

use std::sync::Arc;

use systemprompt_extension::bridge_catalog::{CatalogFreshness, DynBridgeCatalogSource};
use systemprompt_extension::profile_usage::DynProfileUsageSource;
use systemprompt_extension::router::{
    AgentCatalog, ConsumerCatalog, DynAgentCatalog, DynConsumerCatalog, DynPersonalCredentialNames,
};
use systemprompt_gateway::GatewayHostHandles;
use systemprompt_gateway::surface::views::{
    BridgeEventStream, BridgeReleaseSource, GatewayManifestSigner, GatewaySettingsView,
};
use systemprompt_governance::authz::SubjectProviderSet;
use systemprompt_identifiers::UserId;
use systemprompt_models::auth::DynRequestAuthenticator;
use systemprompt_models::bridge::manifest::{AgentEntry, SkillEntry};
use systemprompt_oauth::repository::{BridgeHostPrefsRepository, BridgeSessionRepository};
use systemprompt_security::http::resolve_client_ip;
use systemprompt_traits::BoxedSource;
use systemprompt_users::UserRepository;

/// The repositories the bridge routes read that `gateway-http` builds in its
/// own provide.
#[derive(Clone)]
pub struct BridgeRepositories {
    pub users: Arc<UserRepository>,
    pub host_prefs: BridgeHostPrefsRepository,
    pub sessions: BridgeSessionRepository,
    pub profile_usage: Option<DynProfileUsageSource>,
}

impl std::fmt::Debug for BridgeRepositories {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeRepositories").finish_non_exhaustive()
    }
}

/// What every bridge handler reads.
#[derive(Clone)]
pub struct BridgeRouteState {
    pub authenticator: DynRequestAuthenticator,
    pub repos: BridgeRepositories,
    pub catalog: DynBridgeCatalogSource,
    pub signer: Arc<GatewayManifestSigner>,
    pub releases: Arc<BridgeReleaseSource>,
    pub settings: Arc<GatewaySettingsView>,
    pub events: Arc<BridgeEventStream>,
    pub subjects: Arc<SubjectProviderSet>,
    pub personal_credentials: Option<DynPersonalCredentialNames>,
    pub device_sessions: bool,
    pub host: GatewayHostHandles,
}

impl std::fmt::Debug for BridgeRouteState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeRouteState").finish_non_exhaustive()
    }
}

pub fn client_ip(
    request: &axum::extract::Request,
    settings: &GatewaySettingsView,
) -> Option<std::net::IpAddr> {
    resolve_client_ip(
        request.headers(),
        request
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>(),
        settings.trusted_proxies(),
    )
}

pub struct BridgeConsumerCatalog {
    state: BridgeRouteState,
}

impl std::fmt::Debug for BridgeConsumerCatalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BridgeConsumerCatalog")
            .finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
impl ConsumerCatalog for BridgeConsumerCatalog {
    async fn granted_skills(&self, consumer: &UserId) -> Result<Vec<SkillEntry>, BoxedSource> {
        let services = self.state.host.services.view().config();
        let (entries, _) = manifest::assemble_candidate(
            &self.state,
            consumer,
            (*services).clone(),
            CatalogFreshness::Memo,
        )
        .await
        .map_err(|error| -> BoxedSource { Box::new(error) })?;
        Ok(entries.skills)
    }
}

#[async_trait::async_trait]
impl AgentCatalog for BridgeConsumerCatalog {
    async fn offered_agents(&self, user: &UserId) -> Result<Vec<AgentEntry>, BoxedSource> {
        let services = self.state.host.services.view().config();
        let (entries, _) = manifest::assemble_candidate(
            &self.state,
            user,
            (*services).clone(),
            CatalogFreshness::Memo,
        )
        .await
        .map_err(|error| -> BoxedSource { Box::new(error) })?;
        Ok(entries.agents)
    }
}

#[must_use]
pub fn consumer_catalog(state: &BridgeRouteState) -> DynConsumerCatalog {
    Arc::new(BridgeConsumerCatalog {
        state: state.clone(),
    })
}

#[must_use]
pub fn agent_catalog(state: &BridgeRouteState) -> DynAgentCatalog {
    Arc::new(BridgeConsumerCatalog {
        state: state.clone(),
    })
}
