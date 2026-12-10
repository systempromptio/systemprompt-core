//! Tests for `admin config` — the `ConfigSection` model and its YAML helpers,
//! plus the file-oriented branches of `admin config validate`.

#![allow(clippy::all, clippy::pedantic, clippy::nursery, clippy::cargo)]

use std::path::{Path, PathBuf};
use std::str::FromStr;
use systemprompt_identifiers::JobName;

use crate::boot_ctx::bootstrap_ctx;
use systemprompt_cli::CommandContext;
use systemprompt_cli::admin::config::config_section::ConfigSection;
use systemprompt_cli::admin::config::validate::{
    ValidateArgs, execute, unknown_jobs_message, unlisted_jobs_message,
};
use systemprompt_config::yaml_document::{read_yaml_file, write_yaml_file};
use systemprompt_extension::AdmittedSchedule;
use systemprompt_manifest::services::SystemAdminConfig;
use systemprompt_manifest::{
    ContentNegotiationConfig, ExtensionsConfig, PathsConfig, Profile, ProfileDatabaseConfig,
    ProfileType, RateLimitsConfig, RuntimeConfig, SecurityConfig, SecurityHeadersConfig,
    ServerConfig, SiteConfig,
};
use systemprompt_models::artifacts::CliArtifact;
use systemprompt_models::auth::JwtAudience;
use systemprompt_scheduler::{JobConfig, SchedulerConfig};
use systemprompt_test_fixtures::fixture_admitted;

fn schedule() -> AdmittedSchedule {
    AdmittedSchedule::of(fixture_admitted().built()).expect("one owner per job name")
}

fn make_profile(services: &Path) -> Profile {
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
            system: services.parent().unwrap().to_string_lossy().to_string(),
            services: services.to_string_lossy().to_string(),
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

fn boot() -> systemprompt_loader::BootContext {
    systemprompt_test_fixtures::ensure_test_bootstrap()
        .boot
        .clone()
}

fn cfg() -> CommandContext {
    bootstrap_ctx()
}

#[test]
fn config_section_from_str_parses_every_variant_case_insensitively() {
    let cases = [
        ("ai", ConfigSection::Ai),
        ("providers", ConfigSection::Providers),
        ("Gateway", ConfigSection::Gateway),
        ("Content", ConfigSection::Content),
        ("WEB", ConfigSection::Web),
        ("scheduler", ConfigSection::Scheduler),
        ("Agents", ConfigSection::Agents),
        ("mcp", ConfigSection::Mcp),
        ("skills", ConfigSection::Skills),
        ("profile", ConfigSection::Profile),
        ("services", ConfigSection::Services),
    ];
    for (input, expected) in cases {
        assert_eq!(ConfigSection::from_str(input).unwrap(), expected);
    }
}

#[test]
fn config_section_from_str_rejects_unknown_section() {
    let err = ConfigSection::from_str("nope").unwrap_err();
    assert!(
        format!("{err}").contains("Unknown config section"),
        "got: {err}"
    );
}

#[test]
fn config_section_display_round_trips_through_from_str() {
    for section in ConfigSection::all() {
        let text = section.to_string();
        assert_eq!(ConfigSection::from_str(&text).unwrap(), *section);
    }
}

#[test]
fn config_section_all_lists_eleven_unique_sections() {
    let all = ConfigSection::all();
    assert_eq!(all.len(), 11);
    let mut names: Vec<String> = all.iter().map(ToString::to_string).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 11);
}

#[test]
fn read_yaml_file_round_trips_a_written_document() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("doc.yaml");
    let value: serde_yaml::Value =
        serde_yaml::from_str("outer:\n  inner: 7\n  keep: preserved\n").unwrap();

    write_yaml_file(&path, &value).unwrap();
    let read_back = read_yaml_file(&path).unwrap();

    assert_eq!(read_back["outer"]["inner"], serde_yaml::Value::from(7));
    assert_eq!(
        read_back["outer"]["keep"],
        serde_yaml::Value::from("preserved")
    );
}

#[test]
fn read_yaml_file_errors_on_missing_file() {
    let err = read_yaml_file(Path::new("/nonexistent/config/does-not-exist.yaml")).unwrap_err();
    assert!(
        format!("{err:#}").contains("Failed to read file"),
        "got: {err:#}"
    );
}

#[test]
fn read_yaml_file_errors_on_malformed_yaml() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.yaml");
    std::fs::write(&path, "key: [unterminated\n").unwrap();

    let err = read_yaml_file(&path).unwrap_err();
    assert!(
        format!("{err:#}").contains("Failed to parse YAML"),
        "got: {err:#}"
    );
}

#[tokio::test]
async fn validate_schema_flag_returns_the_schema_as_its_only_artifact() {
    let args = ValidateArgs {
        target: None,
        strict: false,
        schema: true,
    };
    let (output, all_valid) = execute(&args, &cfg()).await.unwrap();
    assert!(all_valid);
    assert!(
        !output.should_skip_render(),
        "the schema is the artifact, not a side-channel print"
    );
    let CliArtifact::Text { artifact } = output.artifact() else {
        panic!("expected a text artifact, got {:?}", output.artifact());
    };
    let schema: serde_json::Value = serde_json::from_str(&artifact.content).unwrap();
    assert!(
        schema.get("$schema").is_some(),
        "the text is the Profile JSON schema"
    );
}

#[tokio::test]
async fn validate_accepts_a_serialized_profile_document() {
    let dir = tempfile::tempdir().unwrap();
    let services = dir.path().join("services");
    std::fs::create_dir_all(&services).unwrap();
    let mut profile = make_profile(&services);
    profile.paths.system = ".".to_owned();
    profile.paths.services = "services".to_owned();
    profile.paths.bin = "bin".to_owned();
    profile.paths.storage = None;
    profile.security.signing_key_path = "signing_key.pem".into();
    let profile_path = dir.path().join("profile.yaml");
    std::fs::write(&profile_path, profile.to_yaml().unwrap()).unwrap();

    let args = ValidateArgs {
        target: Some(profile_path.to_string_lossy().to_string()),
        strict: false,
        schema: false,
    };
    let (_output, all_valid) = execute(&args, &cfg()).await.unwrap();
    assert!(all_valid);
}

#[tokio::test]
async fn validate_refuses_a_committed_absolute_temp_path() {
    let dir = tempfile::tempdir().unwrap();
    let services = dir.path().join("services");
    std::fs::create_dir_all(&services).unwrap();
    let profile_path = dir.path().join("profile.yaml");
    std::fs::write(&profile_path, make_profile(&services).to_yaml().unwrap()).unwrap();

    let args = ValidateArgs {
        target: Some(profile_path.to_string_lossy().to_string()),
        strict: false,
        schema: false,
    };
    let err = execute(&args, &cfg()).await.unwrap_err();
    assert!(err.to_string().contains("absolute temp path"), "{err}");
}

#[tokio::test]
async fn validate_rejects_a_malformed_profile_document() {
    let dir = tempfile::tempdir().unwrap();
    let profile_path = dir.path().join("profile.yaml");
    std::fs::write(&profile_path, "name: only-a-name\ntarget: local\n").unwrap();

    let args = ValidateArgs {
        target: Some(profile_path.to_string_lossy().to_string()),
        strict: false,
        schema: false,
    };
    let err = execute(&args, &cfg()).await.unwrap_err();
    assert!(
        format!("{err:#}").contains("invalid profile"),
        "got: {err:#}"
    );
}

#[tokio::test]
async fn validate_reports_missing_file_and_detects_section_from_path() {
    let cases = [
        ("/no/such/ai/config.yaml", "ai"),
        ("/no/such/content/config.yaml", "content"),
        ("/no/such/web/config.yaml", "web"),
        ("/no/such/scheduler/config.yaml", "scheduler"),
        ("/no/such/agents/config.yaml", "agents"),
        ("/no/such/mcp/config.yaml", "mcp"),
        ("/no/such/skills/config.yaml", "skills"),
        ("/no/such/place/profile.yaml", "profile"),
        ("/no/such/config/config.yaml", "services"),
        ("/no/such/place/other.yaml", "unknown"),
    ];

    for (target, expected_section) in cases {
        let args = ValidateArgs {
            target: Some(target.to_string()),
            strict: false,
            schema: false,
        };
        let (output, all_valid) = execute(&args, &cfg()).await.unwrap();
        assert!(!all_valid, "missing file should fail: {target}");
        let json = serde_json::to_value(output.artifact()).unwrap();
        let files = json["items"].as_array().expect("items array in artifact");
        assert_eq!(files.len(), 1, "one file entry for {target}");
        assert_eq!(
            files[0]["section"], expected_section,
            "section for {target}"
        );
        assert_eq!(files[0]["exists"], false);
        assert_eq!(files[0]["error"], "File not found");
    }
}

#[test]
fn validate_accepts_a_scheduler_config_of_registered_jobs() {
    assert!(unknown_jobs_message(&SchedulerConfig::with_system_admin(), &schedule()).is_none());
}

#[test]
fn validate_names_every_unregistered_scheduler_job() {
    let mut config = SchedulerConfig::with_system_admin();
    config
        .jobs
        .push(JobConfig::new(JobName::new("access_control_sync")));
    config.bootstrap_jobs.push(JobName::new("content_sync"));

    let message =
        unknown_jobs_message(&config, &schedule()).expect("phantom job names must fail validation");
    assert!(message.contains("access_control_sync"), "got: {message}");
    assert!(message.contains("content_sync"), "got: {message}");
    assert!(message.contains("infra jobs list"), "got: {message}");
}

#[test]
fn strict_validation_names_registered_jobs_the_config_omits() {
    let config = SchedulerConfig::with_system_admin();
    let message = unlisted_jobs_message(&config, &boot(), &schedule())
        .expect("the built-in set omits the rollups");
    assert!(message.contains("trace_facts_rollup"), "got: {message}");
    assert!(!message.contains("database_cleanup"), "got: {message}");
}

#[test]
fn strict_validation_passes_once_every_job_is_named() {
    let mut config = SchedulerConfig::with_system_admin();
    for name in systemprompt_scheduler::unlisted_job_names(&config, &boot(), &schedule()) {
        config.jobs.push(JobConfig::new(name).disabled());
    }
    assert!(unlisted_jobs_message(&config, &boot(), &schedule()).is_none());
}
