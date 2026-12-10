use systemprompt_manifest::profile::{
    AuditConfig, AuthzConfig, AuthzHookConfig, AuthzMode, GovernanceConfig,
    UNRESTRICTED_ACKNOWLEDGEMENT, default_resource_audiences,
};
use systemprompt_manifest::services::SystemAdminConfig;
use systemprompt_manifest::{
    ContentNegotiationConfig, ExtensionsConfig, PathsConfig, Profile, ProfileDatabaseConfig,
    ProfileType, RateLimitsConfig, RuntimeConfig, SecurityConfig, SecurityHeadersConfig,
    ServerConfig, SiteConfig,
};
use systemprompt_models::auth::JwtAudience;

fn webhook_governance() -> GovernanceConfig {
    GovernanceConfig {
        quota: Default::default(),
        authz: Some(AuthzConfig {
            hook: AuthzHookConfig {
                mode: AuthzMode::Webhook,
                url: Some("https://example.com/api/public/govern/authz".to_string()),
                timeout_ms: 500,
                acknowledgement: None,
            },
        }),
        audit: AuditConfig::default(),
        unapplied_planes: Default::default(),
    }
}

fn server_config() -> ServerConfig {
    ServerConfig {
        host: "127.0.0.1".to_string(),
        port: 8080,
        api_server_url: "http://localhost:8080".to_string(),
        api_internal_url: "http://localhost:8080".to_string(),
        gateway_url: None,
        claim_agent_runs: true,
        external_url: "https://example.com".to_string(),
        extra_cors_origins: Vec::new(),
        api_external_url: "https://example.com".to_string(),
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
    }
}

fn security_config() -> SecurityConfig {
    SecurityConfig {
        issuer: "https://issuer.test".to_string(),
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
    }
}

fn local_paths() -> PathsConfig {
    PathsConfig {
        root: None,
        system: "/tmp/system".to_string(),
        services: "/tmp/services".to_string(),
        bin: "/tmp/bin".to_string(),
        web_path: None,
        storage: Some("/tmp/storage".to_string()),
        geoip_database: None,
        shipped_files: None,
        data: None,
    }
}

fn cloud_paths() -> PathsConfig {
    PathsConfig {
        root: None,
        system: "/app".to_string(),
        services: "/app/services".to_string(),
        bin: "/app/bin".to_string(),
        web_path: Some("/app/web".to_string()),
        storage: Some("/app/storage".to_string()),
        geoip_database: None,
        shipped_files: None,
        data: None,
    }
}

pub(crate) fn valid_profile() -> Profile {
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
        name: "p".to_string(),
        display_name: "Profile P".to_string(),
        target: ProfileType::Local,
        site: SiteConfig {
            name: "Site".to_string(),
            github_link: None,
        },
        database: ProfileDatabaseConfig {
            db_type: "postgres".to_string(),
            external_db_access: false,
            migrate_on_boot: true,
            connection_budget: None,
            schema_install_roles: None,
            pool: None,
        },
        server: server_config(),
        paths: local_paths(),
        security: security_config(),
        rate_limits: RateLimitsConfig::default(),
        runtime: RuntimeConfig::default(),
        cloud: None,
        secrets: None,
        extensions: ExtensionsConfig::default(),
        governance: None,
        judge: Default::default(),
        retention: Default::default(),
        services: Default::default(),
        system_admin: SystemAdminConfig {
            username: "admin".to_string(),
            email: None,
        },
    }
}

pub(crate) fn errors_of(profile: &Profile) -> String {
    profile
        .validate()
        .err()
        .map_or_else(String::new, |e| format!("{e}"))
}

mod storage {
    use super::*;
    use systemprompt_manifest::profile::{StorageBackend, StorageConfig};

    #[test]
    fn local_backend_requires_paths_storage() {
        let mut p = valid_profile();
        p.storage = StorageConfig {
            backend: StorageBackend::Local,
            ..StorageConfig::default()
        };
        p.paths.storage = None;
        assert!(errors_of(&p).contains("paths.storage"));

        p.paths.storage = Some(String::new());
        assert!(errors_of(&p).contains("paths.storage"));

        p.paths.storage = Some("/tmp/storage".to_string());
        assert!(p.validate().is_ok());
    }

    #[test]
    fn shared_local_storage_requires_a_node_local_data_root() {
        let mut p = valid_profile();
        p.storage = StorageConfig {
            backend: StorageBackend::Local,
            shared: true,
            ..StorageConfig::default()
        };
        assert!(errors_of(&p).contains("paths.data"));

        p.paths.data = Some("/var/lib/systemprompt/node".to_string());
        assert!(p.validate().is_ok(), "{:?}", p.validate());

        p.paths.data = Some(String::new());
        assert!(errors_of(&p).contains("paths.data must not be empty"));
    }

    #[test]
    fn storage_section_defaults_to_local_unshared() {
        let p = valid_profile();
        assert_eq!(p.storage.backend, StorageBackend::Local);
        assert!(!p.storage.shared);
    }

    #[test]
    fn storage_section_rejects_unknown_backend_and_fields() {
        let err = serde_json::from_str::<StorageConfig>(r#"{"backend": "azure"}"#)
            .expect_err("azure is not a backend");
        assert!(err.to_string().contains("azure"));
        serde_json::from_str::<StorageConfig>(r#"{"backend": "local", "zone": "x"}"#)
            .expect_err("unknown field must be rejected");
        let cfg: StorageConfig =
            serde_json::from_str(r#"{"shared": true}"#).expect("shared alone parses");
        assert!(cfg.shared);
        assert_eq!(cfg.backend, StorageBackend::Local);
    }
}

mod required_fields {
    use super::*;

    #[test]
    fn valid_local_profile_passes() {
        assert!(valid_profile().validate().is_ok());
    }

    #[test]
    fn empty_name_is_rejected() {
        let mut p = valid_profile();
        p.name = String::new();
        assert!(errors_of(&p).contains("Profile name"));
    }

    #[test]
    fn empty_display_name_is_rejected() {
        let mut p = valid_profile();
        p.display_name = String::new();
        assert!(errors_of(&p).contains("display_name"));
    }

    #[test]
    fn empty_site_name_is_rejected() {
        let mut p = valid_profile();
        p.site.name = String::new();
        assert!(errors_of(&p).contains("Site name"));
    }

    #[test]
    fn empty_host_is_rejected() {
        let mut p = valid_profile();
        p.server.host = String::new();
        assert!(errors_of(&p).contains("Server host"));
    }

    #[test]
    fn empty_external_url_rejected() {
        let mut p = valid_profile();
        p.server.external_url = String::new();
        assert!(errors_of(&p).contains("external_url"));
    }

    #[test]
    fn zero_port_is_rejected() {
        let mut p = valid_profile();
        p.server.port = 0;
        assert!(errors_of(&p).contains("port must be greater than 0"));
    }
}

mod security_settings {
    use super::*;

    #[test]
    fn nonpositive_access_token_expiration_rejected() {
        let mut p = valid_profile();
        p.security.access_token_expiration = 0;
        assert!(errors_of(&p).contains("access_token_expiration must be positive"));
    }

    #[test]
    fn negative_refresh_token_expiration_rejected() {
        let mut p = valid_profile();
        p.security.refresh_token_expiration = -1;
        assert!(errors_of(&p).contains("refresh_token_expiration must be positive"));
    }

    #[test]
    fn zero_api_key_max_lifetime_rejected() {
        let mut p = valid_profile();
        p.security.api_keys.max_lifetime_days = Some(0);
        assert!(errors_of(&p).contains("api_keys.max_lifetime_days must be greater than 0"));
    }

    #[test]
    fn positive_api_key_max_lifetime_accepted() {
        let mut p = valid_profile();
        p.security.api_keys.max_lifetime_days = Some(90);
        assert!(!errors_of(&p).contains("max_lifetime_days"));
    }

    #[test]
    fn issuable_purpose_patterns_accepted() {
        let mut p = valid_profile();
        p.security.api_keys.issuable_purposes =
            vec!["farm:*".to_owned(), "workflow:*:write".to_owned()];
        assert!(!errors_of(&p).contains("issuable_purposes"));
    }

    #[test]
    fn malformed_or_core_issuable_purpose_rejected() {
        for pattern in ["*", "farm:", "document_upload:*", "document_download:*"] {
            let mut p = valid_profile();
            p.security.api_keys.issuable_purposes = vec![pattern.to_owned()];
            assert!(
                errors_of(&p).contains("security.api_keys.issuable_purposes"),
                "{pattern:?} must be rejected"
            );
        }
    }

    #[test]
    fn registration_flags_default_closed() {
        let yaml = "jwt_access_token_expiration: 3600\njwt_refresh_token_expiration: 86400\njwt_audiences: [api]\n";
        let security: SecurityConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(!security.allow_registration);
        assert!(!security.allow_dynamic_client_registration);
        assert_eq!(security.api_keys.max_lifetime_days, None);
        assert!(security.api_keys.issuable_purposes.is_empty());
    }

    #[test]
    fn missing_hook_audience_rejected() {
        let mut p = valid_profile();
        p.security.allowed_resource_audiences = vec![];
        let msg = errors_of(&p);
        assert!(msg.contains("allowed_resource_audiences"));
        assert!(msg.contains("\"hook\""));
    }

    #[test]
    fn empty_jwt_audiences_rejected() {
        let mut p = valid_profile();
        p.security.audiences = vec![];
        assert!(errors_of(&p).contains("jwt_audiences must include at least one first-party"));
    }

    #[test]
    fn non_first_party_jwt_audiences_rejected() {
        let mut p = valid_profile();
        p.security.audiences = vec![JwtAudience::Hook];
        assert!(errors_of(&p).contains("jwt_audiences must include at least one first-party"));
    }

    #[test]
    fn first_party_jwt_audiences_accepted() {
        let mut p = valid_profile();
        p.security.audiences = vec![JwtAudience::Web, JwtAudience::Hook];
        assert!(!errors_of(&p).contains("jwt_audiences"));
    }

    #[test]
    fn the_ui_audience_is_refused_in_jwt_audiences() {
        let mut p = valid_profile();
        p.security.audiences = vec![JwtAudience::Api, JwtAudience::Ui];
        assert!(errors_of(&p).contains("jwt_audiences must not include `ui`"));
    }

    #[test]
    fn the_ui_audience_is_refused_as_a_resource_audience() {
        let mut p = valid_profile();
        p.security.allowed_resource_audiences.push("ui".to_owned());
        assert!(errors_of(&p).contains("allowed_resource_audiences must not include `ui`"));
    }
}

mod database_pool {
    use super::*;
    use systemprompt_manifest::profile::PoolConfig;

    #[test]
    fn absent_pool_passes() {
        let p = valid_profile();
        assert!(!errors_of(&p).contains("database.pool"));
    }

    #[test]
    fn max_connections_over_limit_rejected() {
        let mut p = valid_profile();
        p.database.pool = Some(PoolConfig {
            max_connections: Some(501),
            ..PoolConfig::default()
        });
        assert!(errors_of(&p).contains("database.pool.max_connections"));
    }

    #[test]
    fn zero_max_connections_rejected() {
        let mut p = valid_profile();
        p.database.pool = Some(PoolConfig {
            max_connections: Some(0),
            ..PoolConfig::default()
        });
        assert!(errors_of(&p).contains("database.pool.max_connections"));
    }

    #[test]
    fn zero_session_max_connections_rejected() {
        let mut p = valid_profile();
        p.database.pool = Some(PoolConfig {
            session_max_connections: Some(0),
            ..PoolConfig::default()
        });
        assert!(errors_of(&p).contains("database.pool.session_max_connections"));
    }

    #[test]
    fn zero_acquire_timeout_rejected() {
        let mut p = valid_profile();
        p.database.pool = Some(PoolConfig {
            acquire_timeout_secs: Some(0),
            ..PoolConfig::default()
        });
        assert!(errors_of(&p).contains("acquire_timeout_secs"));
    }

    #[test]
    fn valid_pool_accepted() {
        let mut p = valid_profile();
        p.database.pool = Some(PoolConfig {
            max_connections: Some(100),
            acquire_timeout_secs: Some(15),
            idle_timeout_secs: Some(600),
            max_lifetime_secs: Some(3600),
            statement_cache_capacity: Some(100),
            max_connections_by_role: None,
            session_max_connections: Some(10),
        });
        assert!(!errors_of(&p).contains("database.pool"));
    }
}

mod cors_origins {
    use super::*;

    #[test]
    fn empty_origin_rejected() {
        let mut p = valid_profile();
        p.server.cors_allowed_origins = vec![String::new()];
        assert!(errors_of(&p).contains("CORS origin cannot be empty"));
    }

    #[test]
    fn wildcard_origin_rejected() {
        let mut p = valid_profile();
        p.server.cors_allowed_origins = vec!["*".to_string()];
        assert!(errors_of(&p).contains("'*' is not permitted"));
    }

    #[test]
    fn plain_http_remote_origin_rejected() {
        let mut p = valid_profile();
        p.server.cors_allowed_origins = vec!["http://evil.example.com".to_string()];
        assert!(errors_of(&p).contains("Invalid CORS origin"));
    }

    #[test]
    fn https_origin_accepted() {
        let mut p = valid_profile();
        p.server.cors_allowed_origins = vec!["https://app.example.com".to_string()];
        assert!(!errors_of(&p).contains("CORS"));
    }

    #[test]
    fn loopback_http_origins_accepted() {
        let mut p = valid_profile();
        p.server.cors_allowed_origins = vec![
            "http://localhost:3000".to_string(),
            "http://127.0.0.1:3000".to_string(),
            "http://[::1]:3000".to_string(),
        ];
        assert!(!errors_of(&p).contains("CORS"));
    }
}

mod rate_limits {
    use super::*;

    #[test]
    fn disabled_rate_limits_skip_validation() {
        let mut p = valid_profile();
        p.rate_limits.disabled = true;
        p.rate_limits.burst_multiplier = 0;
        p.rate_limits.contexts_per_second = 0;
        assert!(!errors_of(&p).contains("rate_limits"));
    }

    #[test]
    fn zero_burst_multiplier_rejected() {
        let mut p = valid_profile();
        p.rate_limits.disabled = false;
        p.rate_limits.burst_multiplier = 0;
        assert!(errors_of(&p).contains("burst_multiplier must be greater than 0"));
    }

    #[test]
    fn zero_contexts_rate_rejected() {
        let mut p = valid_profile();
        p.rate_limits.disabled = false;
        p.rate_limits.contexts_per_second = 0;
        assert!(errors_of(&p).contains("contexts_per_second must be greater than 0"));
    }

    #[test]
    fn zero_stream_rate_rejected() {
        let mut p = valid_profile();
        p.rate_limits.disabled = false;
        p.rate_limits.stream_per_second = 0;
        assert!(errors_of(&p).contains("stream_per_second must be greater than 0"));
    }
}

mod cloud_paths_validation {
    use super::*;

    fn cloud_profile() -> Profile {
        let mut p = valid_profile();
        p.target = ProfileType::Cloud;
        p.paths = cloud_paths();
        p.governance = Some(super::webhook_governance());
        p
    }

    #[test]
    fn valid_cloud_profile_passes() {
        assert!(cloud_profile().validate().is_ok());
    }

    #[test]
    fn cloud_profile_rejects_empty_trusted_proxies() {
        let mut p = cloud_profile();
        p.server.trusted_proxies = Vec::new();
        let err = p.validate().unwrap_err().to_string();
        assert!(err.contains("server.trusted_proxies"), "{err}");
    }

    #[test]
    fn local_profile_allows_empty_trusted_proxies() {
        let mut p = valid_profile();
        p.server.trusted_proxies = Vec::new();
        assert!(p.validate().is_ok());
    }

    #[test]
    fn metrics_port_must_differ_from_server_port() {
        let mut p = valid_profile();
        p.server.metrics_port = Some(p.server.port);
        let err = p.validate().unwrap_err().to_string();
        assert!(err.contains("server.metrics_port"), "{err}");
        p.server.metrics_port = Some(p.server.port + 1);
        assert!(p.validate().is_ok());
    }

    #[test]
    fn non_app_system_path_rejected() {
        let mut p = cloud_profile();
        p.paths.system = "/var/system".to_string();
        assert!(errors_of(&p).contains("should start with /app"));
    }

    #[test]
    fn web_path_not_under_app_web_rejected() {
        let mut p = cloud_profile();
        p.paths.web_path = Some("/app/other".to_string());
        assert!(errors_of(&p).contains("/app/web"));
    }

    #[test]
    fn web_path_pointing_at_services_web_rejected() {
        let mut p = cloud_profile();
        p.paths.web_path = Some("/app/services/web".to_string());
        assert!(errors_of(&p).contains("/app/services/web"));
    }

    #[test]
    fn empty_cloud_system_path_rejected() {
        let mut p = cloud_profile();
        p.paths.system = String::new();
        assert!(errors_of(&p).contains("Paths system"));
    }
}

mod governance_validation {
    use super::*;

    fn cloud_profile() -> Profile {
        let mut p = valid_profile();
        p.target = ProfileType::Cloud;
        p.paths = cloud_paths();
        p.governance = Some(webhook_governance());
        p
    }

    #[test]
    fn local_profile_without_governance_passes() {
        let mut p = valid_profile();
        p.governance = None;
        assert!(p.validate().is_ok());
    }

    #[test]
    fn cloud_profile_without_governance_rejected() {
        let mut p = cloud_profile();
        p.governance = None;
        assert!(errors_of(&p).contains("governance.authz is required"));
    }

    #[test]
    fn cloud_profile_with_empty_authz_rejected() {
        let mut p = cloud_profile();
        p.governance = Some(GovernanceConfig {
            quota: Default::default(),
            authz: None,
            audit: AuditConfig::default(),
            unapplied_planes: Default::default(),
        });
        assert!(errors_of(&p).contains("governance.authz is required"));
    }

    #[test]
    fn cloud_webhook_without_url_rejected() {
        let mut p = cloud_profile();
        if let Some(authz) = p.governance.as_mut().and_then(|g| g.authz.as_mut()) {
            authz.hook.url = None;
        }
        assert!(errors_of(&p).contains("governance.authz.hook.url is required"));
    }

    #[test]
    fn cloud_unrestricted_without_acknowledgement_rejected() {
        let mut p = cloud_profile();
        p.governance = Some(GovernanceConfig {
            quota: Default::default(),
            authz: Some(AuthzConfig {
                hook: AuthzHookConfig {
                    mode: AuthzMode::Unrestricted,
                    url: None,
                    timeout_ms: 500,
                    acknowledgement: Some("wrong".to_string()),
                },
            }),
            audit: AuditConfig::default(),
            unapplied_planes: Default::default(),
        });
        assert!(errors_of(&p).contains("requires acknowledgement"));
    }

    #[test]
    fn cloud_unrestricted_with_acknowledgement_passes() {
        let mut p = cloud_profile();
        p.governance = Some(GovernanceConfig {
            quota: Default::default(),
            authz: Some(AuthzConfig {
                hook: AuthzHookConfig {
                    mode: AuthzMode::Unrestricted,
                    url: None,
                    timeout_ms: 500,
                    acknowledgement: Some(UNRESTRICTED_ACKNOWLEDGEMENT.to_string()),
                },
            }),
            audit: AuditConfig::default(),
            unapplied_planes: Default::default(),
        });
        assert!(p.validate().is_ok());
    }
}

#[test]
fn local_trial_is_the_local_target_without_a_cloud_section() {
    let profile = valid_profile();
    assert!(profile.is_local_trial());
}

#[test]
fn a_cloud_target_without_a_cloud_section_is_not_a_local_trial() {
    let mut profile = valid_profile();
    profile.target = ProfileType::Cloud;
    profile.paths = cloud_paths();
    assert!(!profile.is_local_trial());
}
