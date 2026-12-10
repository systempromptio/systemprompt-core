//! A minimal in-memory profile for the bundle boot-path tests.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use std::path::Path;

use systemprompt_manifest::profile::{
    BundleVerification, FetchFailurePolicy, HttpsServicesSource, ServicesProfileConfig,
    ServicesSource, default_resource_audiences,
};
use systemprompt_manifest::services::SystemAdminConfig;
use systemprompt_manifest::{
    ContentNegotiationConfig, ExtensionsConfig, PathsConfig, Profile, ProfileDatabaseConfig,
    ProfileType, RateLimitsConfig, RuntimeConfig, SecurityConfig, SecurityHeadersConfig,
    ServerConfig, SiteConfig,
};
use systemprompt_models::auth::JwtAudience;

// The bundle sources provenance reads, built the way the kernel builds them:
// through the read-only install services view over the profile.
pub fn bundle_sources(profile: &Profile) -> systemprompt_loader::bundle::BundleSources {
    use systemprompt_manifest::services::InstallServicesView;
    use systemprompt_manifest::services::root::{ActiveServicesRoot, ServicesProvenance};
    let base = std::path::PathBuf::from(&profile.paths.services);
    let view = InstallServicesView::of(
        systemprompt_test_fixtures::fixture_services_view(),
        &ActiveServicesRoot {
            path: base.clone(),
            base,
            provenance: ServicesProvenance::Bundled,
        },
        profile,
        systemprompt_loader::bundle::cache_root(profile),
    );
    systemprompt_loader::bundle::BundleSources::of(&view)
}

pub fn https_source(name: &str, url: &str, keys: Vec<String>) -> ServicesSource {
    ServicesSource {
        name: name.to_owned(),
        https: Some(HttpsServicesSource {
            url: url.to_owned(),
            auth_secret: None,
            verify: BundleVerification {
                sha256: None,
                ed25519_public_keys: keys,
            },
        }),
        oci: None,
    }
}

pub fn profile(
    services_root: &Path,
    cache_dir: &Path,
    sources: Vec<ServicesSource>,
    on_fetch_failure: FetchFailurePolicy,
) -> Profile {
    Profile {
        storage: Default::default(),
        observability: Default::default(),
        config_planes: Default::default(),
        licence: Default::default(),
        notifications: Default::default(),
        mcp_events: Default::default(),
        brain: Default::default(),
        remote: Default::default(),
        device_sessions: Default::default(),
        name: "p".to_owned(),
        display_name: "Profile P".to_owned(),
        target: ProfileType::Local,
        site: SiteConfig {
            name: "Site".to_owned(),
            github_link: None,
        },
        database: ProfileDatabaseConfig {
            db_type: "postgres".to_owned(),
            external_db_access: false,
            migrate_on_boot: true,
            connection_budget: None,
            schema_install_roles: None,
            pool: None,
        },
        server: ServerConfig {
            host: "127.0.0.1".to_owned(),
            port: 8080,
            api_server_url: "http://localhost:8080".to_owned(),
            api_internal_url: "http://localhost:8080".to_owned(),
            gateway_url: None,
            claim_agent_runs: true,
            external_url: "https://example.com".to_owned(),
            extra_cors_origins: Vec::new(),
            api_external_url: "https://example.com".to_owned(),
            use_https: false,
            cors_allowed_origins: vec![],
            content_negotiation: ContentNegotiationConfig::default(),
            security_headers: SecurityHeadersConfig::default(),
            instance_id: None,
            metrics_port: None,
            max_concurrent_streams: systemprompt_manifest::config::DEFAULT_MAX_CONCURRENT_STREAMS,
            role: Default::default(),
            advertise_url: None,
            max_in_flight: None,
            max_probe_in_flight: std::num::NonZeroU32::new(64).expect("non-zero"),
            max_route_body_bytes: 16 * 1024 * 1024,
            analytics_queue: Default::default(),
            shutdown: Default::default(),
            trusted_proxies: vec!["fc00::/7".parse().expect("cidr")],
        },
        paths: PathsConfig {
            root: None,
            system: "/tmp/system".to_owned(),
            services: services_root.to_string_lossy().into_owned(),
            bin: "/tmp/bin".to_owned(),
            web_path: None,
            storage: None,
            geoip_database: None,
            shipped_files: None,
            data: None,
        },
        security: SecurityConfig {
            issuer: "https://issuer.test".to_owned(),
            access_token_expiration: 3600,
            refresh_token_expiration: 86400,
            audiences: vec![JwtAudience::Api],
            allowed_resource_audiences: default_resource_audiences(),
            allow_registration: true,
            allow_dynamic_client_registration: true,
            api_keys: Default::default(),
            login_page_url: None,
            ui_session: Default::default(),
            authorize: Default::default(),
            restricted_roles: Default::default(),
            anonymous_access: Default::default(),
            signing_key_path: std::path::PathBuf::from("/tmp/test-signing-key.pem"),
            trusted_issuers: vec![],
            id_jag_ttl_secs: systemprompt_manifest::profile::DEFAULT_ID_JAG_TTL_SECS,
        },
        rate_limits: RateLimitsConfig::default(),
        runtime: RuntimeConfig::default(),
        cloud: None,
        secrets: None,
        extensions: ExtensionsConfig::default(),
        governance: None,
        judge: Default::default(),
        retention: Default::default(),
        services: ServicesProfileConfig {
            port_offset: 0,
            sources,
            cache_dir: Some(cache_dir.to_string_lossy().into_owned()),
            on_fetch_failure,
        },
        system_admin: SystemAdminConfig {
            username: "admin".to_owned(),
            email: None,
        },
    }
}
