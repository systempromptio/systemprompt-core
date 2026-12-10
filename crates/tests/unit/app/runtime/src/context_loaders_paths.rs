//! Loader arms of `GeoIpDatabase::open` /
//! `load_content_config` not reachable from the existing tests:
//! a valid MaxMind database (Some arm) and a content-config path that exists
//! but cannot be read (it is a directory).

use std::path::PathBuf;

use systemprompt_analytics::GeoIpDatabase;
use systemprompt_config::paths::AppPaths;
use systemprompt_manifest::Config;
use systemprompt_manifest::profile::{
    ContentNegotiationConfig, PathsConfig, RateLimitsConfig, SecurityHeadersConfig,
};

fn fixture_config(geoip: Option<String>) -> Config {
    Config {
        instance_id: systemprompt_identifiers::InstanceId::new("t"),
        metrics_port: None,
        max_concurrent_streams: 16,
        role: Default::default(),
        advertise_url: None,
        max_in_flight: None,
        max_probe_in_flight: std::num::NonZeroU32::new(64).expect("non-zero"),
        max_route_body_bytes: 16 * 1024 * 1024,
        shutdown: Default::default(),
        sitename: "t".to_string(),
        database_type: "postgres".to_string(),
        database_url: "postgres://x/y".to_string(),
        database_write_url: None,
        database_session_url: None,
        github_link: String::new(),
        system_path: "/tmp".to_string(),
        services_path: "/tmp".to_string(),
        bin_path: "/tmp".to_string(),
        skills_path: "/tmp".to_string(),
        settings_path: "/tmp".to_string(),
        content_config_path: String::new(),
        geoip_database_path: geoip,
        web_path: String::new(),
        web_config_path: String::new(),
        web_metadata_path: String::new(),
        host: "127.0.0.1".to_string(),
        port: 8080,
        api_server_url: "http://127.0.0.1".to_string(),
        api_internal_url: "http://127.0.0.1".to_string(),
        claim_agent_runs: true,
        api_external_url: "http://base.example".to_string(),
        jwt_issuer: "https://issuer.test".to_string(),
        jwt_access_token_expiration: 3600,
        jwt_refresh_token_expiration: 86_400,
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

fn app_paths_for(system: &std::path::Path) -> AppPaths {
    let paths = PathsConfig {
        root: None,
        system: system.display().to_string(),
        services: system.join("services").display().to_string(),
        bin: system.join("bin").display().to_string(),
        web_path: Some(system.join("web").display().to_string()),
        storage: Some(system.join("storage").display().to_string()),
        geoip_database: None,
        shipped_files: None,
        data: None,
    };
    AppPaths::from_profile(
        &paths,
        systemprompt_manifest::PathResolution::Canonicalize,
        None,
    )
    .expect("app paths")
}

fn valid_mmdb_path() -> String {
    systemprompt_test_fixtures::repo_path(
        "crates/tests/unit/domain/analytics/fixtures/GeoIP2-City-Test.mmdb",
    )
    .display()
    .to_string()
}

#[test]
fn load_geoip_database_returns_reader_for_valid_mmdb() {
    let db = GeoIpDatabase::open(Some(&valid_mmdb_path())).expect("valid mmdb loads");
    assert!(db.reader().is_some(), "a valid .mmdb must produce a reader");
}

#[test]
fn load_geoip_database_errors_for_invalid_mmdb() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let bogus = tmp.path().join("not-a-database.mmdb");
    std::fs::write(&bogus, b"this is not a maxmind database").expect("write bogus mmdb");
    let db = GeoIpDatabase::open(Some(&bogus.display().to_string()));
    assert!(
        db.is_err(),
        "a configured but invalid .mmdb must fail startup"
    );
}

#[test]
fn load_content_config_returns_none_when_path_is_unreadable() {
    let tmp = tempfile::tempdir().expect("tempdir");
    // content_config path resolves to <system>/services/content/config.yaml;
    // make it a directory so exists() passes but read_to_string fails.
    std::fs::create_dir_all(tmp.path().join("services/content/config.yaml"))
        .expect("mkdir config.yaml directory");
    let app_paths = app_paths_for(tmp.path());
    let cfg = fixture_config(None);

    let loaded = systemprompt_runtime::load_content_config(&cfg, &app_paths);
    assert!(
        loaded.is_none(),
        "an unreadable content config degrades to None"
    );
}

#[test]
fn load_content_config_returns_none_when_file_is_missing() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let app_paths = app_paths_for(tmp.path());
    let cfg = fixture_config(None);

    let loaded = systemprompt_runtime::load_content_config(&cfg, &app_paths);
    assert!(
        loaded.is_none(),
        "a missing content config degrades to None"
    );
}

#[test]
fn load_content_config_returns_none_for_malformed_yaml() {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(tmp.path().join("services/content")).expect("mkdir content dir");
    std::fs::write(
        tmp.path().join("services/content/config.yaml"),
        ": : not yaml [",
    )
    .expect("write malformed content config");
    let app_paths = app_paths_for(tmp.path());
    let cfg = fixture_config(None);

    let loaded = systemprompt_runtime::load_content_config(&cfg, &app_paths);
    assert!(
        loaded.is_none(),
        "a malformed content config degrades to None"
    );
}

#[test]
fn load_content_config_rewrites_organization_urls() {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(tmp.path().join("services/content")).expect("mkdir content dir");
    std::fs::write(
        tmp.path().join("services/content/config.yaml"),
        "metadata:\n  structured_data:\n    organization:\n      logo: /images/logo.svg\n",
    )
    .expect("write content config");
    let app_paths = app_paths_for(tmp.path());
    let cfg = fixture_config(None);

    let loaded = systemprompt_runtime::load_content_config(&cfg, &app_paths)
        .expect("valid content config loads");
    assert_eq!(
        loaded.metadata.structured_data.organization.url,
        "http://base.example"
    );
    assert_eq!(
        loaded.metadata.structured_data.organization.logo,
        "http://base.example/images/logo.svg"
    );
}
