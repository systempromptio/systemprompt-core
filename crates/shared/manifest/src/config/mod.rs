//! Runtime [`Config`] and validation helpers.
//!
//! [`Config`] is the resolved, flat configuration the boot sequence builds once
//! and hands to its readers. Submodules cover postgres-URL validation.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::PathBuf;
pub use systemprompt_identifiers::InstanceId;
use systemprompt_traits::ConfigProvider;

use crate::profile::{
    AnonymousAccessConfig, AuthorizeConfig, ContentNegotiationConfig, RestrictedRoles,
    SecurityHeadersConfig, TrustedIssuer, UiSessionConfig,
};
use systemprompt_models::auth::{IssuablePurposes, JwtAudience};

mod machine;
mod paths;
mod validation;
mod view;

pub use machine::MachineIdentity;
pub use paths::PathNotConfiguredError;
pub use validation::validate_postgres_url;
pub use view::ConfigView;

pub const DEFAULT_MAX_CONCURRENT_STREAMS: usize = 256;

#[must_use]
pub fn stable_instance_id(lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    // Why: Kubernetes exposes the pod name through the downward API as
    // POD_NAME, which survives a `hostname:` override in the pod spec; Fly does
    // not export HOSTNAME to application processes, and FLY_MACHINE_ID is the
    // stable per-machine identity it does export.
    ["POD_NAME", "HOSTNAME", "FLY_MACHINE_ID"]
        .iter()
        .find_map(|name| {
            lookup(name)
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
        })
}

// Why: every process that boots a local profile on one machine — the host,
// the MCP servers and agents it spawns, and a CLI run against the same
// profile — must resolve one id, and a process on another machine never the
// same one, because the service registry, the instance claim, scheduler claims
// and outbox origin are keyed by it.
#[must_use]
pub fn local_instance_id(
    profile: &crate::profile::Profile,
    machine: &MachineIdentity,
) -> InstanceId {
    InstanceId::new(format!("local-{}-{machine}", profile.name))
}

#[derive(Clone)]
pub struct Config {
    pub instance_id: InstanceId,
    pub metrics_port: Option<u16>,
    pub max_concurrent_streams: usize,
    pub role: crate::profile::NodeRole,
    pub advertise_url: Option<String>,
    pub claim_agent_runs: bool,
    pub max_in_flight: Option<std::num::NonZeroU32>,
    pub max_probe_in_flight: std::num::NonZeroU32,
    pub max_route_body_bytes: usize,
    pub shutdown: crate::profile::ShutdownConfig,
    pub sitename: String,
    pub database_type: String,
    pub database_url: String,
    pub database_write_url: Option<String>,
    pub database_session_url: Option<String>,
    pub github_link: String,
    pub system_path: String,
    pub services_path: String,
    pub bin_path: String,
    pub skills_path: String,
    pub settings_path: String,
    pub content_config_path: String,
    pub geoip_database_path: Option<String>,
    pub web_path: String,
    pub web_config_path: String,
    pub web_metadata_path: String,
    pub host: String,
    pub port: u16,
    pub api_server_url: String,
    pub api_internal_url: String,
    pub api_external_url: String,
    pub jwt_issuer: String,
    pub jwt_access_token_expiration: i64,
    pub jwt_refresh_token_expiration: i64,
    pub jwt_audiences: Vec<JwtAudience>,
    pub allowed_resource_audiences: Vec<String>,
    pub trusted_issuers: Vec<TrustedIssuer>,
    pub id_jag_ttl_secs: i64,
    pub signing_key_path: PathBuf,
    pub use_https: bool,
    pub rate_limits: crate::profile::RateLimitsConfig,
    pub retention: crate::profile::RetentionConfig,
    pub planes: crate::profile::ConfigPlanesConfig,
    pub cors_allowed_origins: Vec<String>,
    pub trusted_proxies: Vec<ipnet::IpNet>,
    pub is_cloud: bool,
    pub content_negotiation: ContentNegotiationConfig,
    pub security_headers: SecurityHeadersConfig,
    pub allow_registration: bool,
    pub allow_dynamic_client_registration: bool,
    pub api_key_max_lifetime_days: Option<u32>,
    pub api_key_issuable_purposes: IssuablePurposes,
    pub login_page_url: Option<String>,
    pub ui_session: UiSessionConfig,
    pub authorize: AuthorizeConfig,
    pub restricted_roles: RestrictedRoles,
    pub anonymous_access: AnonymousAccessConfig,
    pub system_admin_username: String,
    pub system_admin_email: Option<systemprompt_identifiers::Email>,
}

const REDACTED: &str = "<redacted>";

// Why: `database_url` carries the password; a `?config` in any log line must
// not print it.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("instance_id", &self.instance_id)
            .field("metrics_port", &self.metrics_port)
            .field("max_concurrent_streams", &self.max_concurrent_streams)
            .field("role", &self.role)
            .field("advertise_url", &self.advertise_url)
            .field("claim_agent_runs", &self.claim_agent_runs)
            .field("max_in_flight", &self.max_in_flight)
            .field("max_probe_in_flight", &self.max_probe_in_flight)
            .field("max_route_body_bytes", &self.max_route_body_bytes)
            .field("shutdown", &self.shutdown)
            .field("sitename", &self.sitename)
            .field("database_type", &self.database_type)
            .field("database_url", &REDACTED)
            .field("database_write_url", &REDACTED)
            .field("database_session_url", &REDACTED)
            .field("github_link", &self.github_link)
            .field("system_path", &self.system_path)
            .field("services_path", &self.services_path)
            .field("bin_path", &self.bin_path)
            .field("skills_path", &self.skills_path)
            .field("settings_path", &self.settings_path)
            .field("content_config_path", &self.content_config_path)
            .field("geoip_database_path", &self.geoip_database_path)
            .field("web_path", &self.web_path)
            .field("web_config_path", &self.web_config_path)
            .field("web_metadata_path", &self.web_metadata_path)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("api_server_url", &self.api_server_url)
            .field("api_internal_url", &self.api_internal_url)
            .field("api_external_url", &self.api_external_url)
            .field("jwt_issuer", &self.jwt_issuer)
            .field(
                "jwt_access_token_expiration",
                &self.jwt_access_token_expiration,
            )
            .field(
                "jwt_refresh_token_expiration",
                &self.jwt_refresh_token_expiration,
            )
            .field("jwt_audiences", &self.jwt_audiences)
            .field(
                "allowed_resource_audiences",
                &self.allowed_resource_audiences,
            )
            .field("trusted_issuers", &self.trusted_issuers)
            .field("id_jag_ttl_secs", &self.id_jag_ttl_secs)
            .field("signing_key_path", &self.signing_key_path)
            .field("use_https", &self.use_https)
            .field("rate_limits", &self.rate_limits)
            .field("retention", &self.retention)
            .field("planes", &self.planes)
            .field("cors_allowed_origins", &self.cors_allowed_origins)
            .field("trusted_proxies", &self.trusted_proxies)
            .field("is_cloud", &self.is_cloud)
            .field("content_negotiation", &self.content_negotiation)
            .field("security_headers", &self.security_headers)
            .field("allow_registration", &self.allow_registration)
            .field(
                "allow_dynamic_client_registration",
                &self.allow_dynamic_client_registration,
            )
            .field("api_key_max_lifetime_days", &self.api_key_max_lifetime_days)
            .field("api_key_issuable_purposes", &self.api_key_issuable_purposes)
            .field("login_page_url", &self.login_page_url)
            .field("ui_session", &self.ui_session)
            .field("authorize", &self.authorize)
            .field("restricted_roles", &self.restricted_roles)
            .field("anonymous_access", &self.anonymous_access)
            .field("system_admin_username", &self.system_admin_username)
            .field("system_admin_email", &self.system_admin_email)
            .finish()
    }
}

impl Config {
    pub fn logs_path(&self) -> String {
        format!("{}/logs", self.system_path)
    }
}

impl ConfigProvider for Config {
    fn get(&self, key: &str) -> Option<String> {
        match key {
            "database_type" => Some(self.database_type.clone()),
            "database_url" => Some(self.database_url.clone()),
            "database_write_url" => self.database_write_url.clone(),
            "database_session_url" => self.database_session_url.clone(),
            "host" => Some(self.host.clone()),
            "port" => Some(self.port.to_string()),
            "system_path" => Some(self.system_path.clone()),
            "services_path" => Some(self.services_path.clone()),
            "bin_path" => Some(self.bin_path.clone()),
            "skills_path" => Some(self.skills_path.clone()),
            "settings_path" => Some(self.settings_path.clone()),
            "content_config_path" => Some(self.content_config_path.clone()),
            "web_path" => Some(self.web_path.clone()),
            "web_config_path" => Some(self.web_config_path.clone()),
            "web_metadata_path" => Some(self.web_metadata_path.clone()),
            "sitename" => Some(self.sitename.clone()),
            "github_link" => Some(self.github_link.clone()),
            "api_server_url" => Some(self.api_server_url.clone()),
            "api_external_url" => Some(self.api_external_url.clone()),
            "jwt_issuer" => Some(self.jwt_issuer.clone()),
            "is_cloud" => Some(self.is_cloud.to_string()),
            "instance_id" => Some(self.instance_id.as_str().to_owned()),
            "max_concurrent_streams" => Some(self.max_concurrent_streams.to_string()),
            "role" => Some(self.role.to_string()),
            _ => None,
        }
    }

    fn database_url(&self) -> &str {
        &self.database_url
    }

    fn database_write_url(&self) -> Option<&str> {
        self.database_write_url.as_deref()
    }

    fn system_path(&self) -> &str {
        &self.system_path
    }

    fn api_port(&self) -> u16 {
        self.port
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
