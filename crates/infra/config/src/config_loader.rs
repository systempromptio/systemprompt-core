//! Build a [`Config`] from a validated profile and install it into
//! the global cell.
//!
//! These functions are the bridge from the bootstrap layer (profile +
//! secrets) into the runtime [`Config`] singleton consumed by the rest
//! of the application.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use std::path::{Path, PathBuf};

use systemprompt_identifiers::InstanceId;
use systemprompt_manifest::Config;
use systemprompt_manifest::config::validate_postgres_url;
use systemprompt_manifest::profile::{Profile, RestrictedRoles};
use systemprompt_manifest::secrets::Secrets;
use systemprompt_models::auth::IssuablePurposes;

use crate::bootstrap::LoadedProfile;
use crate::error::{ConfigError, ConfigResult};
use crate::path_validation::{format_path_errors, validate_profile_paths};

struct BuildConfigPaths {
    system: String,
    skills: String,
    settings: String,
    content_config: String,
    web: String,
    web_config: String,
    web_metadata: String,
}

/// The credentials a [`Config`] carries: the database URLs. An API process
/// takes them from its secrets document, an MCP child from the environment it
/// was spawned with.
#[derive(Clone)]
pub struct ConfigCredentials {
    pub url: String,
    pub write_url: Option<String>,
    pub session_url: Option<String>,
}

impl std::fmt::Debug for ConfigCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigCredentials").finish_non_exhaustive()
    }
}

impl ConfigCredentials {
    #[must_use]
    pub fn from_secrets(secrets: &Secrets) -> Self {
        Self {
            url: secrets.database_url.clone(),
            write_url: secrets.database_write_url.clone(),
            session_url: secrets.database_session_url.clone(),
        }
    }
}

pub fn build_from_profile(
    loaded: &LoadedProfile,
    secrets: &ConfigCredentials,
    services_root: Option<&Path>,
) -> ConfigResult<Config> {
    let profile = loaded.profile();
    let profile_path = loaded.path().to_string_lossy().into_owned();

    let overridden = services_root.map(|root| profile.paths.with_services_root(root));
    let paths_config = overridden.as_ref().unwrap_or(&profile.paths);

    let path_report = validate_profile_paths(profile, &profile_path, services_root);
    if path_report.has_errors() {
        return Err(ConfigError::ProfilePathReport {
            message: format_path_errors(&path_report, &profile_path),
        });
    }

    let system_path = canonicalize_path(&profile.paths.system, "system")?;

    let skills_path = paths_config.skills();
    let settings_path = require_yaml_path("config", Some(&paths_config.config()))?;
    let content_config_path = paths_config.content_config();
    let web_path = paths_config.web_path_resolved();
    let web_config_path = require_yaml_path("web_config", Some(&paths_config.web_config()))?;
    let web_metadata_path = require_yaml_path("web_metadata", Some(&paths_config.web_metadata()))?;

    let paths = BuildConfigPaths {
        system: system_path,
        skills: skills_path,
        settings: settings_path,
        content_config: content_config_path,
        web: web_path,
        web_config: web_config_path,
        web_metadata: web_metadata_path,
    };
    let config = build_config(profile, secrets, paths, paths_config.services.clone())?;

    validate_database_config(&config)?;
    Ok(config)
}

fn canonicalize_path(path: &str, name: &str) -> ConfigResult<String> {
    std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|source| ConfigError::CanonicalizePath {
            name: name.to_owned(),
            source,
        })
}

fn require_yaml_path(field: &str, value: Option<&str>) -> ConfigResult<String> {
    let path = value.ok_or_else(|| ConfigError::MissingProfilePath {
        field: field.to_owned(),
    })?;

    let content = std::fs::read_to_string(path).map_err(|source| ConfigError::ReadProfilePath {
        field: field.to_owned(),
        path: PathBuf::from(path),
        source,
    })?;

    serde_yaml::from_str::<serde_yaml::Value>(&content).map_err(|source| {
        ConfigError::InvalidProfileYaml {
            field: field.to_owned(),
            path: PathBuf::from(path),
            source,
        }
    })?;

    Ok(path.to_owned())
}

pub fn resolve_instance_id(profile: &Profile) -> ConfigResult<InstanceId> {
    if let Some(id) = &profile.server.instance_id {
        return Ok(id.clone());
    }
    match systemprompt_manifest::config::stable_instance_id(|name| std::env::var(name).ok()) {
        Some(id) => Ok(InstanceId::new(id)),
        None if profile.target.is_cloud() => Err(ConfigError::InstanceIdUnresolved),
        None => systemprompt_manifest::config::MachineIdentity::probe()
            .map(|machine| systemprompt_manifest::config::local_instance_id(profile, &machine))
            .ok_or(ConfigError::InstanceIdUnresolved),
    }
}

fn build_config(
    profile: &Profile,
    secrets: &ConfigCredentials,
    paths: BuildConfigPaths,
    services_path: String,
) -> ConfigResult<Config> {
    let system_admin_username = resolve_system_admin_username(profile)?;

    let instance_id = resolve_instance_id(profile)?;

    Ok(Config {
        instance_id,
        metrics_port: profile.server.metrics_port,
        max_concurrent_streams: profile.server.max_concurrent_streams,
        role: profile.server.role,
        advertise_url: profile.server.advertise_url.clone(),
        claim_agent_runs: profile.server.claim_agent_runs,
        max_in_flight: profile.server.max_in_flight,
        max_probe_in_flight: profile.server.max_probe_in_flight,
        max_route_body_bytes: profile.server.max_route_body_bytes,
        shutdown: profile.server.shutdown,
        sitename: profile.site.name.clone(),
        database_type: profile.database.db_type.clone(),
        database_url: secrets.url.clone(),
        database_write_url: secrets.write_url.clone(),
        database_session_url: secrets.session_url.clone(),
        github_link: profile
            .site
            .github_link
            .clone()
            .unwrap_or_else(|| "https://github.com/systemprompt/systemprompt-os".to_owned()),
        system_path: paths.system.clone(),
        services_path,
        bin_path: profile.paths.bin.clone(),
        skills_path: paths.skills,
        settings_path: paths.settings,
        content_config_path: paths.content_config,
        geoip_database_path: profile.paths.geoip_database.clone(),
        web_path: paths.web,
        web_config_path: paths.web_config,
        web_metadata_path: paths.web_metadata,
        host: profile.server.host.clone(),
        port: profile.server.port,
        api_server_url: profile.server.api_server_url.clone(),
        api_internal_url: profile.server.api_internal_url.clone(),
        api_external_url: profile.server.api_external_url.clone(),
        jwt_issuer: profile.security.issuer.clone(),
        jwt_access_token_expiration: profile.security.access_token_expiration,
        jwt_refresh_token_expiration: profile.security.refresh_token_expiration,
        jwt_audiences: profile.security.audiences.clone(),
        allowed_resource_audiences: profile.security.allowed_resource_audiences.clone(),
        trusted_issuers: profile.security.trusted_issuers.clone(),
        id_jag_ttl_secs: profile.security.id_jag_ttl_secs,
        signing_key_path: resolve_signing_key_path(
            &profile.security.signing_key_path,
            &paths.system,
        ),
        use_https: profile.server.use_https,
        rate_limits: profile.rate_limits,
        retention: profile.retention,
        planes: profile.config_planes.clone(),
        cors_allowed_origins: profile.server.cors_allowed_origins.clone(),
        trusted_proxies: profile.server.trusted_proxies.clone(),
        is_cloud: profile.target.is_cloud(),
        content_negotiation: profile.server.content_negotiation.clone(),
        security_headers: profile.server.security_headers.clone(),
        allow_registration: profile.security.allow_registration,
        allow_dynamic_client_registration: profile.security.allow_dynamic_client_registration,
        api_key_max_lifetime_days: profile.security.api_keys.max_lifetime_days,
        api_key_issuable_purposes: IssuablePurposes::from_patterns(
            &profile.security.api_keys.issuable_purposes,
        )
        .map_err(ConfigError::IssuablePurposes)?,
        login_page_url: profile.security.login_page_url.clone(),
        ui_session: profile.security.ui_session,
        authorize: profile.security.authorize,
        restricted_roles: RestrictedRoles::compile(&profile.security.restricted_roles)
            .map_err(ConfigError::RestrictedRoles)?,
        anonymous_access: profile.security.anonymous_access,
        system_admin_username,
        system_admin_email: profile.system_admin.email.clone(),
    })
}

fn resolve_system_admin_username(profile: &Profile) -> ConfigResult<String> {
    let env_override = std::env::var("SYSTEMPROMPT_SYSTEM_ADMIN")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(name) = env_override {
        return Ok(name);
    }
    let profile_value = profile.system_admin.username.trim();
    if profile_value.is_empty() {
        return Err(ConfigError::MissingSystemAdmin);
    }
    Ok(profile_value.to_owned())
}

fn resolve_signing_key_path(profile_path: &Path, system_path: &str) -> PathBuf {
    if profile_path.is_absolute() {
        return profile_path.to_path_buf();
    }
    if system_path.is_empty() {
        return profile_path.to_path_buf();
    }
    PathBuf::from(system_path).join(profile_path)
}

pub fn validate_database_config(config: &Config) -> ConfigResult<()> {
    let db_type = config.database_type.to_lowercase();

    if db_type != "postgres" && db_type != "postgresql" {
        return Err(ConfigError::UnsupportedDatabaseType {
            db_type: config.database_type.clone(),
        });
    }

    validate_postgres_url(&config.database_url).map_err(ConfigError::InvalidDatabaseUrl)?;
    for url in [&config.database_write_url, &config.database_session_url]
        .into_iter()
        .flatten()
    {
        validate_postgres_url(url).map_err(ConfigError::InvalidDatabaseUrl)?;
    }
    Ok(())
}
