//! Runtime projection of the gateway configuration.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use systemprompt_identifiers::ModelId;
use systemprompt_models::association::VouchedApps;
use systemprompt_models::bridge::clients::ClientVersionFloors;

use crate::services::gateway::config::{
    BridgeInstanceSpec, BridgeReleasesSpec, GatewayConfigSpec, HarnessReleasesSpec, QuotaFaultMode,
    default_auth_scheme, default_inference_path_prefix,
};
use crate::services::gateway::override_rule::SystemPromptRule;
use crate::services::gateway::route::GatewayRoute;

/// Runtime gateway configuration: the post-resolution shape every non-loader
/// caller sees.
///
/// Not `Deserialize`: the only legal construction paths are
/// [`GatewayConfigSpec::resolve`] for the production loader and direct
/// struct-literal construction in tests.
#[derive(Debug, Clone)]
pub struct GatewayConfig {
    pub enabled: bool,
    pub routes: Vec<GatewayRoute>,
    pub default_model: Option<ModelId>,
    pub quota_fault_mode: QuotaFaultMode,
    pub require_scopes: Vec<systemprompt_identifiers::ScopeDimension>,
    pub automatic_prompt_caching: bool,
    pub auth_scheme: String,
    pub inference_path_prefix: String,
    pub system_prompt_overrides: Vec<SystemPromptRule>,
    pub bridge_releases: Option<BridgeReleasesSpec>,
    pub harness_releases: Option<HarnessReleasesSpec>,
    pub bridge_instance: Option<BridgeInstanceSpec>,
}

impl Default for GatewayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            routes: Vec::new(),
            default_model: None,
            quota_fault_mode: QuotaFaultMode::default(),
            require_scopes: Vec::new(),
            automatic_prompt_caching: true,
            auth_scheme: default_auth_scheme(),
            inference_path_prefix: default_inference_path_prefix(),
            system_prompt_overrides: Vec::new(),
            bridge_releases: None,
            harness_releases: None,
            bridge_instance: None,
        }
    }
}

impl GatewayConfig {
    #[must_use]
    pub fn find_route(&self, id: &str) -> Option<&GatewayRoute> {
        self.routes.iter().find(|route| route.id.as_str() == id)
    }

    #[must_use]
    pub fn vouched_apps(&self) -> Option<&VouchedApps> {
        self.bridge_instance
            .as_ref()
            .map(|instance| &instance.vouched_apps)
    }

    #[must_use]
    pub fn client_version_floors(&self) -> ClientVersionFloors {
        self.bridge_instance
            .as_ref()
            .map_or_else(ClientVersionFloors::default, |instance| {
                instance.clients.version_floors()
            })
    }

    #[must_use]
    pub fn local_app_artifact(&self, feed_platform: &str) -> Option<(String, semver::Version)> {
        self.bridge_instance.as_ref().and_then(|instance| {
            instance
                .clients
                .local_artifact(feed_platform)
                .map(|(dir, version)| (dir.to_owned(), version.clone()))
        })
    }

    #[must_use]
    pub fn serves_app_download(&self, platform: &str) -> bool {
        self.bridge_instance
            .as_ref()
            .is_some_and(|instance| instance.clients.serves_download(platform))
    }

    #[must_use]
    pub fn serves_desktop_download(&self, feed_platform: &str) -> bool {
        self.bridge_instance
            .as_ref()
            .is_some_and(|instance| instance.clients.serves_desktop_download(feed_platform))
    }

    #[must_use]
    pub fn to_spec(&self) -> GatewayConfigSpec {
        GatewayConfigSpec {
            enabled: self.enabled,
            routes: self.routes.clone(),
            default_model: self.default_model.clone(),
            quota_fault_mode: self.quota_fault_mode,
            require_scopes: self.require_scopes.clone(),
            automatic_prompt_caching: self.automatic_prompt_caching,
            auth_scheme: self.auth_scheme.clone(),
            inference_path_prefix: self.inference_path_prefix.clone(),
            system_prompt_overrides: self.system_prompt_overrides.clone(),
            bridge_releases: self.bridge_releases.clone(),
            harness_releases: self.harness_releases.clone(),
            bridge_instance: self.bridge_instance.clone(),
        }
    }
}
