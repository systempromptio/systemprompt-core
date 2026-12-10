//! Tests for the `cloud profile edit` settings prompts, driven through
//! `ScriptedPrompter` against an in-memory profile fixture.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use std::path::PathBuf;

use systemprompt_cli::interactive::ScriptedPrompter;
use systemprompt_cloud_entry::cli::profile::edit_document::ProfileEdit;
use systemprompt_cloud_entry::cli::profile::edit_settings::{
    edit_runtime_settings, edit_security_settings, edit_server_settings,
};
use systemprompt_manifest::services::SystemAdminConfig;
use systemprompt_manifest::{
    ContentNegotiationConfig, Environment, ExtensionsConfig, LogLevel, PathsConfig, Profile,
    ProfileDatabaseConfig, ProfileType, RateLimitsConfig, RuntimeConfig, SecurityConfig,
    SecurityHeadersConfig, ServerConfig, SiteConfig,
};
use systemprompt_models::auth::JwtAudience;

fn scripted(answers: &[&str]) -> ScriptedPrompter {
    ScriptedPrompter::new(answers.iter().map(|s| (*s).to_owned()))
}

fn make_profile() -> Profile {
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
        name: "test".to_string(),
        display_name: "Test".to_string(),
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
        server: ServerConfig {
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
        },
        paths: PathsConfig {
            root: None,
            system: "/tmp/test/system".to_string(),
            services: "/tmp/test/services".to_string(),
            bin: "/tmp/test/bin".to_string(),
            web_path: None,
            storage: None,
            geoip_database: None,
            shipped_files: None,
            data: None,
        },
        security: SecurityConfig {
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
            signing_key_path: PathBuf::from("/tmp/test-signing-key.pem"),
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
        services: Default::default(),
        system_admin: SystemAdminConfig {
            username: "admin".to_string(),
            email: None,
        },
    }
}

struct Edited {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    edit: ProfileEdit,
}

fn open_edit() -> Edited {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("profile.yaml");
    std::fs::write(&path, serde_yaml::to_string(&make_profile()).unwrap()).unwrap();
    let edit = ProfileEdit::open(&path).unwrap();
    Edited {
        _dir: dir,
        path,
        edit,
    }
}

fn saved(edited: Edited) -> Profile {
    edited.edit.save().expect("save succeeds");
    Profile::load_from_path(&edited.path).expect("saved profile loads")
}

#[test]
fn edit_server_settings_applies_scripted_answers() {
    let mut edited = open_edit();
    let prompter = scripted(&["0.0.0.0", "9090", "https://public.example.com"]);

    edit_server_settings(&prompter, &mut edited.edit).expect("edit succeeds");

    let profile = saved(edited);
    assert_eq!(profile.server.host, "0.0.0.0");
    assert_eq!(profile.server.port, 9090);
    assert_eq!(profile.server.external_url, "https://public.example.com");
}

#[test]
fn edit_server_settings_keeps_defaults_on_empty_answers() {
    let mut edited = open_edit();
    let prompter = scripted(&["", "", ""]);

    edit_server_settings(&prompter, &mut edited.edit).expect("edit succeeds");

    assert!(edited.edit.changed().is_empty());
    let profile = saved(edited);
    assert_eq!(profile.server.host, "127.0.0.1");
    assert_eq!(profile.server.port, 8080);
}

#[test]
fn edit_server_settings_rejects_non_numeric_port() {
    let mut edited = open_edit();
    let prompter = scripted(&["localhost", "not-a-port"]);

    let err = edit_server_settings(&prompter, &mut edited.edit).unwrap_err();
    assert!(err.to_string().contains("Invalid port"), "{err:#}");
}

#[test]
fn edit_security_settings_applies_scripted_answers() {
    let mut edited = open_edit();
    let prompter = scripted(&["7200", "172800"]);

    edit_security_settings(&prompter, &mut edited.edit).expect("edit succeeds");

    let profile = saved(edited);
    assert_eq!(profile.security.access_token_expiration, 7200);
    assert_eq!(profile.security.refresh_token_expiration, 172_800);
}

#[test]
fn edit_security_settings_rejects_non_numeric_expiration() {
    let mut edited = open_edit();
    let prompter = scripted(&["soon"]);

    let err = edit_security_settings(&prompter, &mut edited.edit).unwrap_err();
    assert!(
        err.to_string().contains("Invalid access token expiration"),
        "{err:#}"
    );
}

#[test]
fn edit_runtime_settings_applies_selected_options() {
    let mut edited = open_edit();
    let prompter = scripted(&["3", "2"]);

    edit_runtime_settings(&prompter, &mut edited.edit).expect("edit succeeds");

    let profile = saved(edited);
    assert_eq!(profile.runtime.environment, Environment::Production);
    assert_eq!(profile.runtime.log_level, LogLevel::Verbose);
}

#[test]
fn edit_runtime_settings_out_of_range_selection_errors() {
    let mut edited = open_edit();
    let prompter = scripted(&["9"]);

    let err = edit_runtime_settings(&prompter, &mut edited.edit).unwrap_err();
    assert!(err.to_string().contains("out of range"));
}

#[test]
fn edit_runtime_settings_exhausted_prompter_errors() {
    let mut edited = open_edit();
    let prompter = scripted(&["0"]);

    let err = edit_runtime_settings(&prompter, &mut edited.edit).unwrap_err();
    assert!(err.to_string().contains("exhausted"));
}

const HOST_PLACEHOLDER: &str = "${SP_EDIT_DOC_UNSET_HOST:-127.0.0.1}";

fn read_raw(path: &std::path::Path) -> serde_yaml::Value {
    serde_yaml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn saving_an_edit_keeps_untouched_placeholders_and_writes_the_changed_leaf() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("profile.yaml");
    let mut raw = serde_yaml::to_value(make_profile()).unwrap();
    raw["server"]["host"] = serde_yaml::Value::String(HOST_PLACEHOLDER.to_owned());
    std::fs::write(&path, serde_yaml::to_string(&raw).unwrap()).unwrap();

    let mut edit = ProfileEdit::open(&path).unwrap();
    assert_eq!(edit.text("server.host").unwrap(), HOST_PLACEHOLDER);
    edit_server_settings(&scripted(&["", "9090", ""]), &mut edit).unwrap();
    edit.save().unwrap();

    let saved = read_raw(&path);
    assert_eq!(
        saved["server"]["host"],
        serde_yaml::Value::String(HOST_PLACEHOLDER.to_owned()),
        "an untouched placeholder must survive the save"
    );
    assert_eq!(saved["server"]["port"], serde_yaml::Value::from(9090));
}

#[cfg(unix)]
#[test]
fn saving_into_a_read_only_directory_is_refused_and_leaves_the_file_whole() {
    use std::os::unix::fs::PermissionsExt;

    let mut edited = open_edit();
    let before = std::fs::read_to_string(&edited.path).unwrap();
    edit_server_settings(&scripted(&["0.0.0.0", "", ""]), &mut edited.edit).unwrap();
    let dir = edited.path.parent().unwrap().to_path_buf();

    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    let result = edited.edit.save();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();

    let error = result.expect_err("a read-only profile directory refuses the write");
    assert!(format!("{error:#}").contains("read-only"), "{error:#}");
    assert_eq!(std::fs::read_to_string(&edited.path).unwrap(), before);
}
