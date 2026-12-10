use std::path::{Path, PathBuf};

use systemprompt_identifiers::ExtensionId;
use systemprompt_manifest::profile::{
    ProfileError, ProfileView, expand_home, resolve_path, resolve_with_home,
};
use systemprompt_manifest::services::SystemAdminConfig;
use systemprompt_manifest::{
    CloudConfig, CloudValidationMode, ContentNegotiationConfig, Environment, ExtensionsConfig,
    LogLevel, OutputFormat, PathsConfig, Profile, ProfileDatabaseConfig, ProfileStyle, ProfileType,
    RateLimitsConfig, RuntimeConfig, SecurityConfig, SecurityHeadersConfig, ServerConfig,
    SiteConfig,
};
use systemprompt_models::auth::JwtAudience;

fn make_paths_config(base: &str) -> PathsConfig {
    PathsConfig {
        root: None,
        system: format!("{base}/system"),
        services: format!("{base}/services"),
        bin: format!("{base}/bin"),
        web_path: None,
        storage: None,
        geoip_database: None,
        shipped_files: None,
        data: None,
    }
}

fn make_server_config() -> ServerConfig {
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
        trusted_proxies: Vec::new(),
    }
}

fn make_security_config() -> SecurityConfig {
    SecurityConfig {
        issuer: "https://issuer.test".to_string(),
        access_token_expiration: 3600,
        refresh_token_expiration: 86400,
        audiences: vec![JwtAudience::Api],
        allowed_resource_audiences: vec![],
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

fn make_profile(name: &str) -> Profile {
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
        name: name.to_string(),
        display_name: format!("Test {name}"),
        target: ProfileType::Local,
        site: SiteConfig {
            name: "Test Site".to_string(),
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
        server: make_server_config(),
        paths: PathsConfig {
            storage: Some("/tmp/test/storage".to_string()),
            ..make_paths_config("/tmp/test")
        },
        security: make_security_config(),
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

#[test]
fn resolve_path_returns_absolute_unchanged() {
    let result = resolve_path(Path::new("/base"), "/absolute/path");
    assert_eq!(result, "/absolute/path");
}

#[test]
fn resolve_path_resolves_relative_against_base() {
    let result = resolve_path(Path::new("/base/dir"), "relative/path");
    assert!(result.contains("relative/path"));
    assert!(result.starts_with('/'));
}

#[test]
fn resolve_path_resolves_dot_relative() {
    let result = resolve_path(Path::new("/base/dir"), "./subdir");
    assert!(result.contains("subdir"));
}

#[test]
fn resolve_path_resolves_parent_relative() {
    let result = resolve_path(Path::new("/base/dir"), "../sibling");
    assert!(result.contains("sibling"));
}

#[test]
fn resolve_path_with_empty_relative() {
    let result = resolve_path(Path::new("/base"), "");
    assert!(result.contains("base"));
}

#[test]
fn expand_home_with_tilde_prefix() {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let result = expand_home("~/documents/file.txt");
    let expected = PathBuf::from(home).join("documents/file.txt");
    assert_eq!(result, expected);
}

#[test]
fn expand_home_without_tilde() {
    let result = expand_home("/absolute/path");
    assert_eq!(result, PathBuf::from("/absolute/path"));
}

#[test]
fn expand_home_relative_without_tilde() {
    let result = expand_home("relative/path");
    assert_eq!(result, PathBuf::from("relative/path"));
}

#[test]
fn expand_home_just_tilde() {
    let result = expand_home("~");
    assert_eq!(result, PathBuf::from("~"));
}

#[test]
fn expand_home_tilde_no_slash() {
    let result = expand_home("~other");
    assert_eq!(result, PathBuf::from("~other"));
}

#[test]
fn resolve_with_home_absolute_path() {
    let result = resolve_with_home(Path::new("/base"), "/absolute/path");
    assert_eq!(result, PathBuf::from("/absolute/path"));
}

#[test]
fn resolve_with_home_tilde_path() {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let result = resolve_with_home(Path::new("/base"), "~/docs");
    let expected = PathBuf::from(home).join("docs");
    assert_eq!(result, expected);
}

#[test]
fn resolve_with_home_relative_path() {
    let result = resolve_with_home(Path::new("/base"), "relative/path");
    assert_eq!(result, PathBuf::from("/base/relative/path"));
}

#[test]
fn mask_secret_empty_value() {
    assert_eq!(Profile::mask_secret("", 4), "(not set)");
}

#[test]
fn mask_secret_shorter_than_visible() {
    assert_eq!(Profile::mask_secret("abc", 4), "***");
}

#[test]
fn mask_secret_equal_to_visible() {
    assert_eq!(Profile::mask_secret("abcd", 4), "***");
}

#[test]
fn mask_secret_longer_than_visible() {
    assert_eq!(Profile::mask_secret("abcdefgh", 4), "abcd...");
}

#[test]
fn mask_secret_visible_zero() {
    assert_eq!(Profile::mask_secret("any", 0), "...");
}

#[test]
fn mask_secret_visible_one() {
    assert_eq!(Profile::mask_secret("ab", 1), "a...");
}

#[test]
fn mask_secret_single_char_visible_one() {
    assert_eq!(Profile::mask_secret("x", 1), "***");
}

#[test]
fn mask_database_url_with_password() {
    let result = Profile::mask_database_url("postgres://user:secret@localhost:5432/db");
    assert!(result.contains("***"));
    assert!(result.contains("@localhost:5432/db"));
    assert!(!result.contains("secret"));
}

#[test]
fn mask_database_url_without_at_sign() {
    let url = "sqlite:///path/to/db.sqlite";
    assert_eq!(Profile::mask_database_url(url), url);
}

#[test]
fn mask_database_url_at_sign_but_no_colon() {
    let url = "user@host/db";
    assert_eq!(Profile::mask_database_url(url), url);
}

#[test]
fn is_masked_database_url_with_triple_star() {
    assert!(Profile::is_masked_database_url(
        "postgres://user:***@localhost"
    ));
}

#[test]
fn is_masked_database_url_with_eight_stars() {
    assert!(Profile::is_masked_database_url(
        "postgres://user:********@localhost"
    ));
}

#[test]
fn is_masked_database_url_plain_url() {
    assert!(!Profile::is_masked_database_url(
        "postgres://user:pass@localhost"
    ));
}

#[test]
fn profile_style_dev() {
    let profile = make_profile("dev");
    assert_eq!(profile.profile_style(), ProfileStyle::Development);
}

#[test]
fn profile_style_development() {
    let profile = make_profile("development");
    assert_eq!(profile.profile_style(), ProfileStyle::Development);
}

#[test]
fn profile_style_local() {
    let profile = make_profile("local");
    assert_eq!(profile.profile_style(), ProfileStyle::Development);
}

#[test]
fn profile_style_prod() {
    let profile = make_profile("prod");
    assert_eq!(profile.profile_style(), ProfileStyle::Production);
}

#[test]
fn profile_style_production() {
    let profile = make_profile("production");
    assert_eq!(profile.profile_style(), ProfileStyle::Production);
}

#[test]
fn profile_style_staging() {
    let profile = make_profile("staging");
    assert_eq!(profile.profile_style(), ProfileStyle::Staging);
}

#[test]
fn profile_style_stage() {
    let profile = make_profile("stage");
    assert_eq!(profile.profile_style(), ProfileStyle::Staging);
}

#[test]
fn profile_style_test() {
    let profile = make_profile("test");
    assert_eq!(profile.profile_style(), ProfileStyle::Test);
}

#[test]
fn profile_style_testing() {
    let profile = make_profile("testing");
    assert_eq!(profile.profile_style(), ProfileStyle::Test);
}

#[test]
fn profile_style_custom() {
    let profile = make_profile("my-custom-profile");
    assert_eq!(profile.profile_style(), ProfileStyle::Custom);
}

#[test]
fn profile_style_case_insensitive() {
    let profile = make_profile("PROD");
    assert_eq!(profile.profile_style(), ProfileStyle::Production);
}

#[test]
fn profile_type_local_is_local() {
    assert!(ProfileType::Local.is_local());
    assert!(!ProfileType::Local.is_cloud());
}

#[test]
fn profile_type_cloud_is_cloud() {
    assert!(ProfileType::Cloud.is_cloud());
    assert!(!ProfileType::Cloud.is_local());
}

#[test]
fn profile_type_default_is_local() {
    assert_eq!(ProfileType::default(), ProfileType::Local);
}

#[test]
fn profile_type_serde_roundtrip() {
    let local = ProfileType::Local;
    let json = serde_json::to_string(&local).unwrap();
    let deserialized: ProfileType = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized, local);
}

#[test]
fn profile_type_cloud_serde_roundtrip() {
    let cloud = ProfileType::Cloud;
    let json = serde_json::to_string(&cloud).unwrap();
    let deserialized: ProfileType = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized, cloud);
}

#[test]
fn profile_to_yaml_roundtrip() {
    let profile = make_profile("test");
    let yaml = profile.to_yaml().unwrap();
    assert!(yaml.contains("name: test"));
    assert!(yaml.contains("display_name:"));
}

#[test]
fn from_yaml_rejects_legacy_top_level_sections_with_migrate_hint() {
    let base = make_profile("test").to_yaml().unwrap();
    let path = Path::new("/tmp/test/profile.yaml");

    for (key, extra) in [
        ("providers", "providers: []\n"),
        ("gateway", "gateway:\n  enabled: true\n"),
        ("evaluation", "evaluation: {}\n"),
    ] {
        let yaml = format!("{base}{extra}");
        let err = Profile::from_yaml(&yaml, path).expect_err("legacy section must be rejected");
        assert!(
            matches!(&err, ProfileError::LegacyShape { key: k, .. } if k == key),
            "unexpected error for {key}: {err:?}"
        );
        let message = err.to_string();
        assert!(message.contains(key), "{message}");
        assert!(
            message.contains("systemprompt admin config migrate"),
            "{message}"
        );
    }
}

#[test]
fn paths_config_skills() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.skills(), "/app/services/skills");
}

#[test]
fn paths_config_config() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.config(), "/app/services/config/config.yaml");
}

#[test]
fn paths_config_ai_config() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.ai_config(), "/app/services/ai/config.yaml");
}

#[test]
fn paths_config_content_config() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.content_config(), "/app/services/content/config.yaml");
}

#[test]
fn paths_config_web_config() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.web_config(), "/app/services/web/config.yaml");
}

#[test]
fn paths_config_web_metadata() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.web_metadata(), "/app/services/web/metadata.yaml");
}

#[test]
fn paths_config_plugins() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.plugins(), "/app/services/plugins");
}

#[test]
fn paths_config_hooks() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.hooks(), "/app/services/hooks");
}

#[test]
fn paths_config_agents() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.agents(), "/app/services/agents");
}

#[test]
fn paths_config_web_path_resolved_default() {
    let paths = make_paths_config("/app");
    assert_eq!(paths.web_path_resolved(), "/app/system/web");
}

#[test]
fn paths_config_web_path_resolved_custom() {
    let mut paths = make_paths_config("/app");
    paths.web_path = Some("/custom/web".to_string());
    assert_eq!(paths.web_path_resolved(), "/custom/web");
}

#[test]
fn paths_config_storage_resolved_none() {
    let paths = make_paths_config("/app");
    assert!(paths.storage_resolved().is_none());
}

#[test]
fn paths_config_storage_resolved_some() {
    let mut paths = make_paths_config("/app");
    paths.storage = Some("/data/storage".to_string());
    assert_eq!(paths.storage_resolved(), Some("/data/storage"));
}

#[test]
fn paths_config_geoip_resolved_none() {
    let paths = make_paths_config("/app");
    assert!(paths.geoip_database_resolved().is_none());
}

#[test]
fn paths_config_geoip_resolved_some() {
    let mut paths = make_paths_config("/app");
    paths.geoip_database = Some("/data/geoip.mmdb".to_string());
    assert_eq!(paths.geoip_database_resolved(), Some("/data/geoip.mmdb"));
}

#[test]
fn paths_config_resolve_relative_to() {
    let mut paths = PathsConfig {
        root: None,
        system: "system".to_string(),
        services: "services".to_string(),
        bin: "bin".to_string(),
        web_path: Some("web".to_string()),
        storage: Some("storage".to_string()),
        geoip_database: Some("geoip.mmdb".to_string()),
        shipped_files: None,
        data: None,
    };
    paths.resolve_relative_to(Path::new("/base"));
    assert!(paths.system.starts_with('/'));
    assert!(paths.services.starts_with('/'));
    assert!(paths.bin.starts_with('/'));
    assert!(paths.web_path.as_ref().unwrap().starts_with('/'));
    assert!(paths.storage.as_ref().unwrap().starts_with('/'));
    assert!(paths.geoip_database.as_ref().unwrap().starts_with('/'));
}

#[test]
fn paths_config_resolve_relative_to_preserves_absolute() {
    let mut paths = PathsConfig {
        root: None,
        system: "/absolute/system".to_string(),
        services: "/absolute/services".to_string(),
        bin: "/absolute/bin".to_string(),
        web_path: None,
        storage: None,
        geoip_database: None,
        shipped_files: None,
        data: None,
    };
    paths.resolve_relative_to(Path::new("/base"));
    assert_eq!(paths.system, "/absolute/system");
    assert_eq!(paths.services, "/absolute/services");
    assert_eq!(paths.bin, "/absolute/bin");
}

#[test]
fn environment_default_is_development() {
    assert_eq!(Environment::default(), Environment::Development);
}

#[test]
fn environment_display() {
    assert_eq!(Environment::Development.to_string(), "development");
    assert_eq!(Environment::Production.to_string(), "production");
    assert_eq!(Environment::Test.to_string(), "test");
    assert_eq!(Environment::Staging.to_string(), "staging");
}

#[test]
fn environment_from_str() {
    assert_eq!(
        "development".parse::<Environment>().unwrap(),
        Environment::Development
    );
    assert_eq!(
        "production".parse::<Environment>().unwrap(),
        Environment::Production
    );
    assert_eq!("test".parse::<Environment>().unwrap(), Environment::Test);
    assert_eq!(
        "staging".parse::<Environment>().unwrap(),
        Environment::Staging
    );
}

#[test]
fn environment_from_str_invalid() {
    assert!("invalid".parse::<Environment>().is_err());
}

#[test]
fn environment_serde_roundtrip() {
    let env = Environment::Staging;
    let json = serde_json::to_string(&env).unwrap();
    let deserialized: Environment = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized, env);
}

#[test]
fn log_level_default_is_normal() {
    assert_eq!(LogLevel::default(), LogLevel::Normal);
}

#[test]
fn log_level_as_tracing_filter() {
    assert_eq!(LogLevel::Quiet.as_tracing_filter(), "error");
    assert_eq!(LogLevel::Normal.as_tracing_filter(), "info");
    assert_eq!(LogLevel::Verbose.as_tracing_filter(), "debug");
    assert_eq!(LogLevel::Debug.as_tracing_filter(), "trace");
}

#[test]
fn log_level_display() {
    assert_eq!(LogLevel::Quiet.to_string(), "quiet");
    assert_eq!(LogLevel::Normal.to_string(), "normal");
    assert_eq!(LogLevel::Verbose.to_string(), "verbose");
    assert_eq!(LogLevel::Debug.to_string(), "debug");
}

#[test]
fn log_level_from_str() {
    assert_eq!("quiet".parse::<LogLevel>().unwrap(), LogLevel::Quiet);
    assert_eq!("normal".parse::<LogLevel>().unwrap(), LogLevel::Normal);
    assert_eq!("verbose".parse::<LogLevel>().unwrap(), LogLevel::Verbose);
    assert_eq!("debug".parse::<LogLevel>().unwrap(), LogLevel::Debug);
}

#[test]
fn log_level_from_str_invalid() {
    assert!("trace".parse::<LogLevel>().is_err());
}

#[test]
fn output_format_default_is_text() {
    assert_eq!(OutputFormat::default(), OutputFormat::Text);
}

#[test]
fn output_format_display() {
    assert_eq!(OutputFormat::Text.to_string(), "text");
    assert_eq!(OutputFormat::Json.to_string(), "json");
    assert_eq!(OutputFormat::Yaml.to_string(), "yaml");
}

#[test]
fn output_format_from_str() {
    assert_eq!("text".parse::<OutputFormat>().unwrap(), OutputFormat::Text);
    assert_eq!("json".parse::<OutputFormat>().unwrap(), OutputFormat::Json);
    assert_eq!("yaml".parse::<OutputFormat>().unwrap(), OutputFormat::Yaml);
}

#[test]
fn output_format_from_str_invalid() {
    assert!("xml".parse::<OutputFormat>().is_err());
}

#[test]
fn extensions_config_is_disabled() {
    let config = ExtensionsConfig {
        disabled: vec![
            systemprompt_manifest::DisabledExtension::literal(ExtensionId::new("ext-a")),
            systemprompt_manifest::DisabledExtension::literal(ExtensionId::new("ext-b")),
        ],
        ..ExtensionsConfig::default()
    };
    assert!(config.is_disabled(&ExtensionId::new("ext-a")));
    assert!(config.is_disabled(&ExtensionId::new("ext-b")));
    assert!(!config.is_disabled(&ExtensionId::new("ext-c")));
}

#[test]
fn extensions_config_empty_disabled() {
    let config = ExtensionsConfig::default();
    assert!(!config.is_disabled(&ExtensionId::new("anything")));
}

#[test]
fn profile_style_label() {
    assert_eq!(ProfileStyle::Development.label(), "Dev");
    assert_eq!(ProfileStyle::Production.label(), "Prod");
    assert_eq!(ProfileStyle::Staging.label(), "Stage");
    assert_eq!(ProfileStyle::Test.label(), "Test");
    assert_eq!(ProfileStyle::Custom.label(), "Custom");
}

#[test]
fn cloud_validation_mode_default_is_strict() {
    assert_eq!(CloudValidationMode::default(), CloudValidationMode::Strict);
}

#[test]
fn cloud_validation_mode_serde_roundtrip() {
    for mode in [
        CloudValidationMode::Strict,
        CloudValidationMode::Warn,
        CloudValidationMode::Skip,
    ] {
        let json = serde_json::to_string(&mode).unwrap();
        let deserialized: CloudValidationMode = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, mode);
    }
}

#[test]
fn cloud_config_default() {
    let config = CloudConfig::default();
    assert!(config.tenant_id.is_none());
    assert_eq!(config.validation, CloudValidationMode::Strict);
}

#[test]
fn runtime_config_default() {
    let config = RuntimeConfig::default();
    assert_eq!(config.environment, Environment::Development);
    assert_eq!(config.log_level, LogLevel::Normal);
    assert_eq!(config.output_format, OutputFormat::Text);
    assert!(!config.no_color);
    assert!(!config.non_interactive);
}

#[test]
fn rate_limits_config_default_values() {
    let config = RateLimitsConfig::default();
    assert!(!config.disabled);
    assert_eq!(config.oauth_public_per_second, 10);
    assert_eq!(config.oauth_auth_per_second, 10);
    assert_eq!(config.contexts_per_second, 100);
    assert_eq!(config.tasks_per_second, 50);
    assert_eq!(config.burst_multiplier, 3);
}

#[test]
fn content_negotiation_default() {
    let config = ContentNegotiationConfig::default();
    assert!(!config.enabled);
    assert_eq!(config.markdown_suffix, ".md");
}

#[test]
fn security_headers_default() {
    let config = SecurityHeadersConfig::default();
    assert!(config.enabled);
    assert_eq!(
        config.frame_options,
        systemprompt_manifest::profile::FrameOptions::Deny
    );
    assert_eq!(config.content_type_options, "nosniff");
    assert!(config.content_security_policy.is_none());
}

#[test]
fn database_config_serde_roundtrip() {
    let config = ProfileDatabaseConfig {
        db_type: "postgres".to_string(),
        external_db_access: true,
        migrate_on_boot: true,
        connection_budget: None,
        schema_install_roles: None,
        pool: None,
    };
    let json = serde_json::to_string(&config).unwrap();
    let deserialized: ProfileDatabaseConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized.db_type, "postgres");
    assert!(deserialized.external_db_access);
}

#[test]
fn site_config_serde_roundtrip() {
    let config = SiteConfig {
        name: "My Site".to_string(),
        github_link: Some("https://github.com/example".to_string()),
    };
    let json = serde_json::to_string(&config).unwrap();
    let deserialized: SiteConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized.name, "My Site");
    assert_eq!(
        deserialized.github_link.as_deref(),
        Some("https://github.com/example")
    );
}

#[test]
fn site_config_github_link_none() {
    let config = SiteConfig {
        name: "Test".to_string(),
        github_link: None,
    };
    let json = serde_json::to_string(&config).unwrap();
    let deserialized: SiteConfig = serde_json::from_str(&json).unwrap();
    assert!(deserialized.github_link.is_none());
}

#[test]
fn profile_field_access() {
    let profile = make_profile("myprofile");
    assert_eq!(profile.name, "myprofile");
    assert_eq!(profile.display_name, "Test myprofile");
    assert_eq!(profile.server.host, "127.0.0.1");
    assert_eq!(profile.server.port, 8080);
    assert_eq!(profile.database.db_type, "postgres");
    assert!(!profile.database.external_db_access);
}

#[test]
fn validate_rejects_profile_without_hook_resource_audience() {
    let profile = make_profile("missing-hook");
    let err = profile
        .validate()
        .expect_err("empty allowed_resource_audiences must fail validation");
    let msg = format!("{err}");
    assert!(
        msg.contains("allowed_resource_audiences")
            && msg.contains("\"hook\"")
            && msg.contains("hook:govern"),
        "validator must name the missing audience and the scopes that depend on it; got: {msg}"
    );
}

#[test]
fn validate_does_not_flag_audience_when_hook_present() {
    let mut profile = make_profile("with-hook");
    profile.security.allowed_resource_audiences = vec!["hook".to_string()];
    let msg = profile
        .validate()
        .err()
        .map(|e| format!("{e}"))
        .unwrap_or_default();
    assert!(
        !msg.contains("allowed_resource_audiences"),
        "validator must not flag allowed_resource_audiences when \"hook\" is present; got: {msg}"
    );
}

fn server_config_with_trusted_proxies(entries: &str) -> Result<ServerConfig, serde_yaml::Error> {
    let mut value = serde_yaml::to_value(make_server_config()).expect("serialize server config");
    value["trusted_proxies"] = serde_yaml::from_str(entries).expect("parse entries yaml");
    serde_yaml::from_value(value)
}

#[test]
fn trusted_proxies_rejects_malformed_cidr_at_load() {
    let err = server_config_with_trusted_proxies("[\"10.0.0/8\"]")
        .expect_err("a malformed CIDR must fail profile load, not be silently dropped");
    assert!(
        format!("{err}").contains("10.0.0/8"),
        "load error must name the offending entry; got: {err}"
    );
}

#[test]
fn trusted_proxies_accepts_cidr_and_promotes_bare_address() {
    let cfg = server_config_with_trusted_proxies("[\"10.0.0.0/8\", \"192.168.1.5\"]")
        .expect("valid CIDR and bare address must parse");
    let rendered: Vec<String> = cfg
        .trusted_proxies
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(rendered, ["10.0.0.0/8", "192.168.1.5/32"]);
}

fn valid_profile(name: &str) -> Profile {
    let mut profile = make_profile(name);
    profile.security.allowed_resource_audiences = vec!["hook".to_string()];
    profile
}

#[test]
fn validate_accepts_well_formed_profile() {
    valid_profile("ok")
        .validate()
        .expect("a well-formed profile must validate");
}

#[test]
fn validate_rejects_url_without_scheme() {
    let mut profile = valid_profile("bad-url");
    profile.server.api_external_url = "example.com".to_string();
    let err = profile
        .validate()
        .expect_err("a scheme-less URL must fail validation");
    assert!(
        format!("{err}").contains("api_external_url"),
        "validator must name the offending URL field; got: {err}"
    );
}

#[test]
fn validate_rejects_non_http_scheme() {
    let mut profile = valid_profile("bad-scheme");
    profile.security.issuer = "ftp://example.com".to_string();
    let err = profile
        .validate()
        .expect_err("a non-http(s) issuer must fail validation");
    assert!(format!("{err}").contains("security.issuer"), "got: {err}");
}

#[test]
fn validate_rejects_cors_origin_with_path() {
    let mut profile = valid_profile("bad-cors");
    profile.server.cors_allowed_origins = vec!["https://example.com/app".to_string()];
    let err = profile
        .validate()
        .expect_err("a CORS origin carrying a path must fail validation");
    assert!(
        format!("{err}").contains("no path/query/fragment"),
        "got: {err}"
    );
}

#[test]
fn validate_rejects_cors_origin_the_runtime_cannot_match() {
    for origin in [
        "https://App.example.com",
        "https://app.example.com/",
        "https://app.example.com:443",
    ] {
        let mut profile = valid_profile("cors-serialisation");
        profile.server.cors_allowed_origins = vec![origin.to_string()];
        let err = profile
            .validate()
            .expect_err("a non-canonical CORS origin must fail validation");
        assert!(
            format!("{err}").contains("write 'https://app.example.com' instead"),
            "{origin}: got {err}"
        );
    }
}

#[test]
fn validate_accepts_canonical_cors_origin() {
    let mut profile = valid_profile("cors-canonical");
    profile.server.cors_allowed_origins = vec!["https://app.example.com:8443".to_string()];
    profile.validate().expect("a canonical origin validates");
}

#[test]
fn validate_rejects_trusted_issuer_non_https_jwks() {
    use systemprompt_manifest::profile::TrustedIssuer;
    let mut profile = valid_profile("bad-jwks");
    profile.security.trusted_issuers = vec![TrustedIssuer {
        issuer: "https://idp.example.com".to_string(),
        jwks_uri: "http://idp.example.com/keys".to_string(),
        audience: "client-abc".to_string(),
        typ_allowlist: vec![],
        allowed_client_ids: vec![],
        can_issue_id_jag: false,
        link: Default::default(),
    }];
    let err = profile
        .validate()
        .expect_err("a plaintext-http JWKS endpoint must fail validation");
    let msg = format!("{err}");
    assert!(
        msg.contains("jwks_uri") && msg.contains("https"),
        "validator must flag the jwks_uri as https-only; got: {msg}"
    );
}

#[test]
fn validate_rejects_trusted_issuer_malformed_issuer() {
    use systemprompt_manifest::profile::TrustedIssuer;
    let mut profile = valid_profile("bad-issuer");
    profile.security.trusted_issuers = vec![TrustedIssuer {
        issuer: "not-a-url".to_string(),
        jwks_uri: "https://idp.example.com/keys".to_string(),
        audience: "client-abc".to_string(),
        typ_allowlist: vec![],
        allowed_client_ids: vec![],
        can_issue_id_jag: false,
        link: Default::default(),
    }];
    let err = profile
        .validate()
        .expect_err("a malformed trusted-issuer URL must fail validation");
    assert!(
        format!("{err}").contains("trusted_issuers[0].issuer"),
        "got: {err}"
    );
}

#[test]
fn validate_rejects_governance_webhook_malformed_url() {
    use systemprompt_manifest::profile::{
        AuditConfig, AuthzConfig, AuthzHookConfig, AuthzMode, GovernanceConfig,
    };
    let mut profile = valid_profile("bad-webhook");
    profile.governance = Some(GovernanceConfig {
        quota: Default::default(),
        authz: Some(AuthzConfig {
            hook: AuthzHookConfig {
                mode: AuthzMode::Webhook,
                url: Some("example.com/authz".to_string()),
                timeout_ms: 500,
                acknowledgement: None,
            },
        }),
        audit: AuditConfig::default(),
        unapplied_planes: Default::default(),
    });
    let err = profile
        .validate()
        .expect_err("a scheme-less webhook URL must fail validation");
    assert!(
        format!("{err}").contains("governance.authz.hook.url"),
        "got: {err}"
    );
}

#[test]
fn referrer_policy_deserializes_header_token() {
    let policy: systemprompt_manifest::profile::ReferrerPolicy =
        serde_yaml::from_str("same-origin").expect("valid token must parse");
    assert_eq!(policy.header_value(), "same-origin");
    assert!(
        serde_yaml::from_str::<systemprompt_manifest::profile::ReferrerPolicy>("bogus-policy")
            .is_err(),
        "an unknown referrer-policy token must fail load"
    );
}

#[test]
fn profile_view_carries_each_members_settings() {
    let mut profile = make_profile("settings");
    profile.extensions.settings.insert(
        ExtensionId::new("programs"),
        serde_json::json!({"follow_schedules": true}),
    );
    let view = ProfileView::of(&profile);
    assert_eq!(
        view.extension_settings(&ExtensionId::new("programs")),
        Some(&serde_json::json!({"follow_schedules": true}))
    );
    assert!(
        view.extension_settings(&ExtensionId::new("other"))
            .is_none()
    );
}
