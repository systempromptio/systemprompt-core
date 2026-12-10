//! Exercises `GeoIpDatabase::open` and
//! `load_content_config` against synthesised configs that
//! cover both the missing-file and present-file branches.

use std::fs;
use std::path::PathBuf;

use systemprompt_analytics::GeoIpDatabase;
use systemprompt_config::paths::AppPaths;
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::{
    ContentNegotiationConfig, PathsConfig, RateLimitsConfig, SecurityHeadersConfig,
};
use tempfile::tempdir;

fn minimal_config(
    content_config_path: String,
    geoip_database_path: Option<String>,
    system_path: String,
    services_path: String,
) -> Config {
    Config {
        instance_id: systemprompt_manifest::config::InstanceId::new("test-instance"),
        metrics_port: None,
        max_concurrent_streams: 256,
        role: Default::default(),
        advertise_url: None,
        max_in_flight: None,
        max_probe_in_flight: std::num::NonZeroU32::new(64).expect("non-zero"),
        max_route_body_bytes: 16 * 1024 * 1024,
        shutdown: Default::default(),
        sitename: "test".to_string(),
        database_type: "postgres".to_string(),
        database_url: "postgres://u:p@localhost:5432/t".to_string(),
        database_write_url: None,
        database_session_url: None,
        github_link: String::new(),
        system_path,
        services_path,
        bin_path: String::new(),
        skills_path: String::new(),
        settings_path: String::new(),
        content_config_path,
        geoip_database_path,
        web_path: String::new(),
        web_config_path: String::new(),
        web_metadata_path: String::new(),
        host: "127.0.0.1".to_string(),
        port: 8080,
        api_server_url: "http://127.0.0.1:8080".to_string(),
        api_internal_url: "http://127.0.0.1:8080".to_string(),
        claim_agent_runs: true,
        api_external_url: "http://example.test".to_string(),
        jwt_issuer: "https://test.invalid".to_string(),
        jwt_access_token_expiration: 3600,
        jwt_refresh_token_expiration: 604_800,
        jwt_audiences: Vec::new(),
        allowed_resource_audiences: Vec::new(),
        trusted_issuers: Vec::new(),
        id_jag_ttl_secs: 300,
        signing_key_path: PathBuf::new(),
        use_https: false,
        rate_limits: RateLimitsConfig::default(),
        retention: systemprompt_manifest::profile::RetentionConfig::default(),
        planes: Default::default(),
        cors_allowed_origins: Vec::new(),
        trusted_proxies: Vec::new(),
        is_cloud: false,
        content_negotiation: ContentNegotiationConfig::default(),
        security_headers: SecurityHeadersConfig::default(),
        allow_registration: false,
        allow_dynamic_client_registration: true,
        api_key_max_lifetime_days: None,
        api_key_issuable_purposes: Default::default(),
        login_page_url: None,
        ui_session: Default::default(),
        authorize: Default::default(),
        restricted_roles: Default::default(),
        anonymous_access: Default::default(),
        system_admin_username: "admin".to_string(),
        system_admin_email: None,
    }
}

fn make_app_paths(base: &std::path::Path) -> AppPaths {
    let system = base.join("system");
    let services = base.join("services");
    let bin = base.join("bin");
    fs::create_dir_all(&system).expect("mkdir system");
    fs::create_dir_all(&services).expect("mkdir services");
    fs::create_dir_all(&bin).expect("mkdir bin");
    let paths = PathsConfig {
        root: None,
        system: system.to_string_lossy().to_string(),
        services: services.to_string_lossy().to_string(),
        bin: bin.to_string_lossy().to_string(),
        web_path: None,
        storage: Some(base.join("storage").to_string_lossy().to_string()),
        geoip_database: None,
        shipped_files: None,
        data: None,
    };
    AppPaths::from_profile(
        &paths,
        systemprompt_manifest::PathResolution::Canonicalize,
        None,
    )
    .expect("AppPaths from profile")
}

#[test]
fn load_geoip_database_returns_none_when_not_configured() {
    let db = GeoIpDatabase::open(None).expect("unconfigured geoip is not an error");
    assert!(
        db.reader().is_none(),
        "unconfigured geoip must yield no reader"
    );
}

#[test]
fn load_geoip_database_errors_when_path_missing() {
    let db = GeoIpDatabase::open(Some("/does/not/exist.mmdb"));
    assert!(
        db.is_err(),
        "a configured but missing .mmdb must fail startup"
    );
}

#[test]
fn load_content_config_returns_none_when_file_missing() {
    let dir = tempdir().expect("tempdir");
    let paths = make_app_paths(dir.path());
    let cfg = minimal_config(
        String::new(),
        None,
        dir.path().join("system").to_string_lossy().to_string(),
        dir.path().join("services").to_string_lossy().to_string(),
    );
    let content = systemprompt_runtime::load_content_config(&cfg, &paths);
    assert!(content.is_none(), "missing content config must yield None");
}

#[test]
fn load_content_config_returns_none_when_yaml_invalid() {
    let dir = tempdir().expect("tempdir");
    let paths = make_app_paths(dir.path());
    let content_path = dir
        .path()
        .join("services")
        .join("content")
        .join("config.yaml");
    fs::create_dir_all(content_path.parent().expect("parent")).expect("mkdir content");
    fs::write(&content_path, b": : : not valid yaml").expect("write bad yaml");
    let cfg = minimal_config(
        content_path.to_string_lossy().to_string(),
        None,
        dir.path().join("system").to_string_lossy().to_string(),
        dir.path().join("services").to_string_lossy().to_string(),
    );
    let content = systemprompt_runtime::load_content_config(&cfg, &paths);
    assert!(content.is_none(), "bad yaml must yield None");
}

#[test]
fn load_content_config_rewrites_root_relative_logo() {
    let dir = tempdir().expect("tempdir");
    let paths = make_app_paths(dir.path());
    let content_path = dir
        .path()
        .join("services")
        .join("content")
        .join("config.yaml");
    fs::create_dir_all(content_path.parent().expect("parent")).expect("mkdir content");
    let yaml = r#"
content_sources: {}
categories: {}
metadata:
  structured_data:
    organization:
      url: ""
      logo: "/logo.png"
      "@type": "Organization"
      "@context": "https://schema.org"
      name: "Test Org"
"#;
    fs::write(&content_path, yaml).expect("write yaml");
    let cfg = minimal_config(
        content_path.to_string_lossy().to_string(),
        None,
        dir.path().join("system").to_string_lossy().to_string(),
        dir.path().join("services").to_string_lossy().to_string(),
    );
    let content = systemprompt_runtime::load_content_config(&cfg, &paths);
    if let Some(cc) = content {
        let logo = &cc.metadata.structured_data.organization.logo;
        assert!(
            logo.starts_with("http://example.test"),
            "logo must be rewritten with base_url, got {logo}"
        );
    }
}

#[test]
fn load_content_config_parses_minimal_yaml() {
    let dir = tempdir().expect("tempdir");
    let paths = make_app_paths(dir.path());
    let content_path = dir
        .path()
        .join("services")
        .join("content")
        .join("config.yaml");
    fs::create_dir_all(content_path.parent().expect("parent")).expect("mkdir content");
    fs::write(&content_path, b"content_sources: {}\ncategories: {}\n").expect("write yaml");
    let cfg = minimal_config(
        content_path.to_string_lossy().to_string(),
        None,
        dir.path().join("system").to_string_lossy().to_string(),
        dir.path().join("services").to_string_lossy().to_string(),
    );
    let content = systemprompt_runtime::load_content_config(&cfg, &paths);
    assert!(content.is_some(), "valid yaml must parse to Some");
    let cc = content.expect("loaded content config");
    assert_eq!(
        cc.metadata.structured_data.organization.url, "http://example.test",
        "loader must overwrite organization.url with api_external_url",
    );
}
