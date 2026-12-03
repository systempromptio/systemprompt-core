//! Shared full-bootstrap fixture for subprocess tests.
//!
//! Builds a tempdir profile that passes the entire boot pipeline — profile,
//! secrets, paths, startup validation (web branding, AI providers, MCP
//! manifests), JWT signing key, and the system-admin row in the target
//! database — so subprocess tests reach real handler bodies instead of
//! dying inside `run_validation()` or `AppContext::new()`.
//!
//! The fixture is process-global (`OnceLock`); `admin bootstrap` is run once
//! against `DATABASE_URL` to satisfy the system-admin lookup. Its API port is
//! a freshly reserved loopback port, never a well-known one a developer's real
//! server may hold, so a lifecycle command run against it cannot reach that
//! server's port. Building it
//! without `DATABASE_URL` fails the test.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use assert_cmd::Command;
use systemprompt_test_fixtures::test_database_url;
use tempfile::TempDir;

pub const TEST_OAUTH_AT_REST_PEPPER: &str = "test_oauth_at_rest_pepper_for_bootstrap_fixture_zzz";
pub const TEST_ENCRYPTION_MASTER_KEY: &str =
    "2222222222222222222222222222222222222222222222222222222222222222";
pub const TEST_MANIFEST_SIGNING_SEED: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
const UNRESTRICTED_ACKNOWLEDGEMENT: &str = "I understand this disables all authorization";

pub const FIXTURE_AGENT: &str = "covagent";
pub const FIXTURE_EDIT_AGENT: &str = "covedit";
pub const FIXTURE_DELETE_AGENT: &str = "covdelete";
// The MCP server both the fixture services config and the `services` table
// name. Minted once per process because `mcp_stub` upserts the backing
// `services` row keyed on it, and every subprocess test shares one database: a
// fixed name let a concurrently-running test process repoint the row at its own
// wiremock stub, so `plugins mcp call` could resolve another process's port
// (or one whose stub had already gone away).
pub fn fixture_mcp_server() -> &'static str {
    static NAME: OnceLock<String> = OnceLock::new();
    NAME.get_or_init(|| {
        let uuid = uuid::Uuid::new_v4().simple().to_string();
        format!("fixture_mcp_{}", &uuid[..12])
    })
}

pub fn fixture_instance_id() -> &'static str {
    static INSTANCE: OnceLock<String> = OnceLock::new();
    INSTANCE.get_or_init(|| format!("cli-fixture-{}", uuid::Uuid::new_v4().simple()))
}

pub struct FullBootstrap {
    _tmp: TempDir,
    pub profile_path: PathBuf,
    pub services_dir: PathBuf,
    pub system_dir: PathBuf,
    pub api_port: u16,
}

static FULL: OnceLock<FullBootstrap> = OnceLock::new();

pub fn full_fixture() -> &'static FullBootstrap {
    FULL.get_or_init(|| {
        test_database_url();
        build()
    })
}

pub fn systemprompt_bin() -> PathBuf {
    if let Ok(path) = std::env::var("SYSTEMPROMPT_BIN") {
        let p = PathBuf::from(path);
        if p.exists() {
            return p;
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for ancestor in manifest_dir.ancestors() {
        for sub in [
            "target/debug/systemprompt",
            "crates/tests/target/debug/systemprompt",
        ] {
            let candidate = ancestor.join(sub);
            if candidate.exists() {
                return candidate;
            }
        }
    }
    panic!(
        "systemprompt binary not found; prebuild it with `cargo build -p systemprompt --bin \
         systemprompt --features reference` from the repo root, or point SYSTEMPROMPT_BIN at an existing binary"
    );
}

pub fn cli_command_bare() -> Command {
    full_fixture();
    let mut c = Command::new(systemprompt_bin());
    c.env_remove("RUST_LOG");
    c.env_remove("SYSTEMPROMPT_PROFILE");
    c.env("OAUTH_AT_REST_PEPPER", TEST_OAUTH_AT_REST_PEPPER);
    c.env("MANIFEST_SIGNING_SECRET_SEED", TEST_MANIFEST_SIGNING_SEED);
    c.env("SYSTEMPROMPT_CUSTOM_SECRETS", "encryption_master_key");
    c.env("encryption_master_key", TEST_ENCRYPTION_MASTER_KEY);
    c.arg("--non-interactive");
    c.arg("--no-color");
    c.timeout(std::time::Duration::from_secs(120));
    c
}

pub fn cli_command() -> Command {
    let fixture = full_fixture();
    let mut c = Command::new(systemprompt_bin());
    c.env_remove("RUST_LOG");
    c.env_remove("SYSTEMPROMPT_PROFILE");
    c.env("OAUTH_AT_REST_PEPPER", TEST_OAUTH_AT_REST_PEPPER);
    c.env("MANIFEST_SIGNING_SECRET_SEED", TEST_MANIFEST_SIGNING_SEED);
    c.env("SYSTEMPROMPT_CUSTOM_SECRETS", "encryption_master_key");
    c.env("encryption_master_key", TEST_ENCRYPTION_MASTER_KEY);
    c.arg("--non-interactive");
    c.arg("--no-color");
    c.arg("--profile").arg(&fixture.profile_path);
    c.timeout(std::time::Duration::from_secs(120));
    c
}

pub fn announce(flags: &[&str], args: &[&str]) {
    let line: Vec<&str> = flags.iter().chain(args).copied().collect();
    eprintln!("$ systemprompt {}", line.join(" "));
}

pub fn assert_handled(mut cmd: Command) {
    let output = cmd.output().expect("spawn systemprompt");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let code = output.status.code();
    assert!(
        matches!(code, Some(0 | 1)),
        "a handled command exits 0 or 1, got {:?}: {stderr}",
        output.status
    );
    for marker in [
        "panicked at",
        "unrecognized subcommand",
        "unexpected argument",
    ] {
        assert!(
            !stderr.contains(marker),
            "stderr contains `{marker}`: {stderr}"
        );
    }
}

pub fn assert_usage_error(mut cmd: Command, needle: &str) {
    let output = cmd.output().expect("spawn systemprompt");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(2),
        "a clap usage error exits 2: {stderr}"
    );
    assert!(stderr.contains(needle), "stderr lacks `{needle}`: {stderr}");
}

pub fn run(args: &[&str]) {
    announce(&[], args);
    let mut cmd = cli_command();
    cmd.args(args);
    assert_handled(cmd);
}

pub fn usage_error(args: &[&str], needle: &str) {
    announce(&[], args);
    let mut cmd = cli_command();
    cmd.args(args);
    assert_usage_error(cmd, needle);
}

pub fn run_with_formats(args: &[&str]) {
    run(args);
    for format in ["--json", "--yaml"] {
        announce(&[format], args);
        let mut cmd = cli_command();
        cmd.arg(format);
        cmd.args(args);
        assert_handled(cmd);
    }
}

fn build() -> FullBootstrap {
    let api_port = systemprompt_test_fixtures::ReservedPort::loopback().release_for_child();
    build_files(api_port, None, true)
}

pub fn isolated_fixture(api_port: u16) -> FullBootstrap {
    build_files(api_port, Some(api_port), false)
}

fn build_files(api_port: u16, url_port: Option<u16>, bootstrap_admin: bool) -> FullBootstrap {
    let tmp = tempfile::tempdir().expect("create profile tempdir");
    let root = tmp.path().to_path_buf();

    let system_dir = root.join("system");
    let services_dir = root.join("services");

    for dir in [
        "system",
        "system/web",
        "services/config",
        "services/ai",
        "services/content",
        "services/web",
        "services/skills",
        "services/skills/echo_skill",
        "services/agents",
        "services/plugins",
        "services/hooks",
        "services/marketplaces",
        "bin",
        "storage",
    ] {
        std::fs::create_dir_all(root.join(dir)).expect("mkdir profile path");
    }

    std::fs::write(
        services_dir.join("config/config.yaml"),
        render_services_config(59999),
    )
    .expect("write services config");
    std::fs::write(services_dir.join("ai/config.yaml"), AI_CONFIG).expect("write ai config");
    let catalog: serde_yaml::Mapping =
        serde_yaml::from_str(PROVIDERS_CONFIG).expect("fixture catalog parses");
    for (section, value) in catalog {
        let name = section.as_str().expect("section name");
        let mut doc = serde_yaml::Mapping::new();
        doc.insert(section.clone(), value);
        std::fs::write(
            services_dir.join(format!("ai/{name}.yaml")),
            serde_yaml::to_string(&doc).expect("catalog section serializes"),
        )
        .expect("write catalog file");
    }
    std::fs::write(services_dir.join("ai/gateway.yaml"), GATEWAY_CONFIG)
        .expect("write gateway config");
    std::fs::write(
        services_dir.join("skills/echo_skill/config.yaml"),
        "id: echo_skill\nname: Echo Skill\ndescription: Fixture skill for edit coverage\n",
    )
    .expect("write skill config");
    std::fs::write(
        services_dir.join("skills/echo_skill/index.md"),
        "# Echo Skill\n\nEcho the input back.\n",
    )
    .expect("write skill content");
    for (name, port) in [(FIXTURE_EDIT_AGENT, 4788), (FIXTURE_DELETE_AGENT, 4789)] {
        std::fs::write(
            services_dir.join(format!("agents/{name}.yaml")),
            render_extra_agent(name, port),
        )
        .expect("write extra agent");
    }
    std::fs::write(services_dir.join("content/config.yaml"), "{}\n").expect("write content stub");
    std::fs::write(services_dir.join("web/config.yaml"), WEB_CONFIG).expect("write web config");
    std::fs::write(services_dir.join("web/metadata.yaml"), "{}\n").expect("write metadata stub");

    write_signing_key(&system_dir.join("signing_key.pem"));

    std::fs::create_dir_all(root.join("covfix")).expect("mkdir profile dir");
    let profile_path = root.join("covfix/profile.yaml");
    std::fs::write(&profile_path, render_profile(&root, api_port, url_port))
        .expect("write profile.yaml");

    let fixture = FullBootstrap {
        _tmp: tmp,
        profile_path,
        services_dir,
        system_dir,
        api_port,
    };
    if bootstrap_admin {
        bootstrap_system_admin(&fixture);
    }
    fixture
}

fn write_signing_key(path: &Path) {
    let key = systemprompt_test_fixtures::test_key(systemprompt_test_fixtures::AUTHORITY_KEY_INDEX);
    key.write_pem_file(path).expect("write signing key pem");
}

fn bootstrap_system_admin(fixture: &FullBootstrap) {
    let mut c = Command::new(systemprompt_bin());
    c.env_remove("RUST_LOG");
    c.env_remove("SYSTEMPROMPT_PROFILE");
    c.env("OAUTH_AT_REST_PEPPER", TEST_OAUTH_AT_REST_PEPPER);
    c.env("MANIFEST_SIGNING_SECRET_SEED", TEST_MANIFEST_SIGNING_SEED);
    c.env("SYSTEMPROMPT_CUSTOM_SECRETS", "encryption_master_key");
    c.env("encryption_master_key", TEST_ENCRYPTION_MASTER_KEY);
    c.arg("--non-interactive");
    c.arg("--no-color");
    c.arg("--profile").arg(&fixture.profile_path);
    c.args(["admin", "bootstrap", "--email", "testadmin@example.com"]);
    c.timeout(std::time::Duration::from_secs(120));
    // A concurrent test process may have created the admin already; either
    // exit status leaves the row in place, which is all the boot path needs.
    let _ = c.assert();
    normalize_admin_email();
}

// A pre-existing `testadmin` row keeps its original email through bootstrap;
// session-token generation rejects dot-less domains, so repair it in place.
fn normalize_admin_email() {
    let url = test_database_url();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build email-normalize runtime");
    runtime.block_on(async {
        let pool = sqlx::PgPool::connect(&url)
            .await
            .expect("connect to test database");
        sqlx::query(
            "UPDATE users SET email = 'testadmin@example.com'
             WHERE name = 'testadmin' AND email NOT LIKE '%.%'",
        )
        .execute(&pool)
        .await
        .expect("normalize admin email");
    });
}

pub fn point_external_url_at(fixture: &FullBootstrap, port: u16) {
    let profile = std::fs::read_to_string(&fixture.profile_path).expect("read profile.yaml");
    let pointed = profile.replace(
        "  external_url: http://127.0.0.1\n",
        &format!("  external_url: http://127.0.0.1:{port}\n"),
    );
    assert_ne!(
        profile, pointed,
        "the fixture profile names its external URL"
    );
    std::fs::write(&fixture.profile_path, pointed).expect("rewrite profile.yaml");
}

pub fn rewrite_services_config(fixture: &FullBootstrap, mcp_port: u16) {
    std::fs::write(
        fixture.services_dir.join("config/config.yaml"),
        render_services_config(mcp_port),
    )
    .expect("rewrite services config");
}

pub fn enable_fixture_agent(fixture: &FullBootstrap, agent_port: u16) {
    let config_path = fixture.services_dir.join("config/config.yaml");
    let config = std::fs::read_to_string(&config_path).expect("read services config");
    let config = config
        .replacen("port: 4777", &format!("port: {agent_port}"), 1)
        .replacen("enabled: false", "enabled: true", 1)
        .replacen(
            "agent_port_range: [4000, 4999]",
            "agent_port_range: [4000, 9999]",
            1,
        );
    assert!(
        config.contains(&format!("port: {agent_port}")),
        "fixture agent port was not replaced"
    );
    assert!(
        config.contains("agent_port_range: [4000, 9999]"),
        "fixture agent range was not expanded"
    );
    std::fs::write(config_path, config).expect("enable fixture agent");
}

fn render_services_config(mcp_port: u16) -> String {
    SERVICES_CONFIG_TEMPLATE
        .replace("@MCP_PORT@", &mcp_port.to_string())
        .replace("@MCP_NAME@", fixture_mcp_server())
}

fn render_extra_agent(name: &str, port: u16) -> String {
    EXTRA_AGENT_TEMPLATE
        .replace("@NAME@", name)
        .replace("@PORT@", &port.to_string())
}

const EXTRA_AGENT_TEMPLATE: &str = r#"agents:
  @NAME@:
    name: @NAME@
    port: @PORT@
    endpoint: /api/v1/agents/@NAME@/
    enabled: false
    dev_only: false
    is_primary: false
    default: false
    tags: []
    card:
      protocolVersion: 0.3.0
      name: @NAME@
      displayName: Extra Agent
      description: Pre-seeded agent for authoring coverage tests
      version: 1.0.0
      preferredTransport: JSONRPC
      capabilities:
        streaming: true
        pushNotifications: false
      defaultInputModes:
      - text/plain
      defaultOutputModes:
      - text/plain
    metadata:
      systemPrompt: You are a fixture agent.
      mcpServers:
        source: instance
      skills:
        source: instance
      provider: anthropic
      model: claude-sonnet-4-5
      toolModelOverrides: {}
    oauth:
      required: false
      scopes: []
      audience: a2a
"#;

const SERVICES_CONFIG_TEMPLATE: &str = r#"includes:
  - ../agents/covedit.yaml
  - ../agents/covdelete.yaml
agents:
  covagent:
    name: covagent
    port: 4777
    endpoint: /api/v1/agents/covagent/
    enabled: false
    dev_only: false
    is_primary: false
    default: false
    tags: []
    card:
      protocolVersion: 0.3.0
      name: covagent
      displayName: Coverage Agent
      description: Fixture agent for subprocess coverage tests
      version: 1.0.0
      preferredTransport: JSONRPC
      capabilities:
        streaming: true
        pushNotifications: false
      defaultInputModes:
      - text/plain
      defaultOutputModes:
      - text/plain
    metadata:
      systemPrompt: You are a fixture agent.
      mcpServers:
        source: instance
        include:
        - @MCP_NAME@
      skills:
        source: instance
      provider: anthropic
      model: claude-sonnet-4-5
      toolModelOverrides: {}
    oauth:
      required: false
      scopes: []
      audience: a2a
mcp_servers:
  @MCP_NAME@:
    server_type: external
    endpoint: http://127.0.0.1:@MCP_PORT@/mcp
    enabled: true
    tool_policy: allow
    display_in_web: true
    oauth:
      required: false
      scopes: []
      audience: mcp
      client_id: null
settings:
  agent_port_range: [4000, 4999]
  mcp_port_range: [5000, 5999]
"#;

const PROVIDERS_CONFIG: &str = r#"credentials:
  anthropic:
    kind: platform
    secret: anthropic
  openai:
    kind: platform
    secret: openai
providers:
  anthropic:
    credential: anthropic
    endpoints:
      api:
        wire: anthropic
        url: https://api.anthropic.com/v1/messages
  openai:
    credential: openai
    endpoints:
      api:
        wire: openai-chat
        url: https://api.openai.com/v1/chat/completions
models:
  claude-sonnet-4-5:
    clients:
    - claude
    pricing:
      input_per_million: 3.0
      output_per_million: 15.0
      cache_read_per_million: 0.0
  gpt-5:
    clients:
    - openai
    pricing:
      input_per_million: 1.25
      output_per_million: 10.0
      cache_read_per_million: 0.0
deployments:
  claude-sonnet-4-5:
  - anthropic/api
  gpt-5:
  - openai/api
"#;

const GATEWAY_CONFIG: &str = r#"gateway:
  enabled: false
  default_model: claude-sonnet-4-5
"#;

const AI_CONFIG: &str = r#"ai:
  sampling:
    fallback_enabled: false
"#;

const WEB_CONFIG: &str = r#"branding:
  name: fixture-brand
  title: "Fixture Brand"
  description: Fixture brand for subprocess coverage tests
  copyright: 2026 fixture
  themeColor: '#ff0000'
  display_sitename: true
  twitter_handle: '@fixture'
  logo:
    primary:
      svg: /images/logo.svg
  favicon: /images/favicon.ico
fonts:
  body:
    family: OpenSans
    fallback: sans-serif
"#;

fn render_profile(root: &Path, api_port: u16, url_port: Option<u16>) -> String {
    let api_base = url_port.map_or_else(
        || "http://127.0.0.1".to_owned(),
        |port| format!("http://127.0.0.1:{port}"),
    );
    format!(
        r#"name: subprocess_full
display_name: Subprocess Full Bootstrap Profile
target: local
site:
  name: testsite
  github_link: null
database:
  type: postgres
  external_db_access: false
server:
  host: 127.0.0.1
  port: {api_port}
  external_url: {api_base}
  extra_cors_origins:
    - http://127.0.0.1
  content_negotiation:
    enabled: false
    markdown_suffix: .md
  security_headers:
    enabled: true
    hsts: max-age=63072000; includeSubDomains; preload
    frame_options: DENY
    content_type_options: nosniff
    referrer_policy: strict-origin-when-cross-origin
    permissions_policy: camera=()
    content_security_policy: null
  instance_id: {instance_id}
  max_concurrent_streams: 256
  trusted_proxies: []
paths:
  system: {system}
  services: {services}
  bin: {bin}
  web_path: {web}
  storage: {storage}
  geoip_database: null
security:
  jwt_access_token_expiration: 3600
  jwt_refresh_token_expiration: 86400
  jwt_audiences:
    - api
  allowed_resource_audiences:
    - hook
  allow_registration: true
  signing_key_path: signing_key.pem
rate_limits:
  disabled: true
  oauth_public_per_second: 10
  oauth_auth_per_second: 10
  contexts_per_second: 100
  tasks_per_second: 50
  artifacts_per_second: 50
  agent_registry_per_second: 50
  agents_per_second: 20
  mcp_registry_per_second: 50
  mcp_per_second: 200
  stream_per_second: 100
  content_per_second: 50
  burst_multiplier: 3
system_admin:
  username: testadmin
secrets:
  source: env
  secrets_path: fixture-absent-secrets.json
runtime:
  environment: development
  log_level: quiet
  output_format: text
  no_color: true
  non_interactive: true
extensions:
  disabled: []
governance:
  authz:
    hook:
      mode: unrestricted
      timeout_ms: 500
      acknowledgement: "{ack}"
"#,
        system = root.join("system").display(),
        services = root.join("services").display(),
        bin = root.join("bin").display(),
        web = root.join("system/web").display(),
        storage = root.join("storage").display(),
        api_port = api_port,
        api_base = api_base,
        ack = UNRESTRICTED_ACKNOWLEDGEMENT,
        instance_id = fixture_instance_id(),
    )
}
