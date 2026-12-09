//! End-to-end tests for the bridge sync/apply pipeline.
//!
//! [`systemprompt_bridge::sync::run_once`] is the only `pub` entry point that
//! drives the whole pipeline (PAT auth → manifest fetch → plugin-file fetch →
//! staging rename → per-plugin `plugin.json` normalisation → hooks.json → MCP
//! registry publish → host emitters). It is wired against a `wiremock` gateway
//! with the bridge's config and all XDG dirs redirected into tempdirs via
//! `temp_env`. `apply_manifest` itself is `pub(crate)` and therefore not
//! reachable from an external test crate, so `run_once` stands in as the
//! integration driver.
//!
//! Because `run_once` reads process-global config and several `dirs`-resolved
//! locations, those tests build a current-thread tokio runtime *inside* the
//! `temp_env::with_vars` closure (env vars are process-global and `temp_env`
//! serialises them under a mutex).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use systemprompt_bridge::context::{BridgeContext, ProxyMode};
use systemprompt_bridge::gateway::manifest::{
    AgentEntry, AgentId, AgentName, HookEntry, MANIFEST_SCHEMA_VERSION, ManagedMcpServer,
    PluginEntry, PluginFile, SignedManifest, SkillEntry, UserInfo, ValidatedUrl,
};
use systemprompt_bridge::gateway::manifest_version::ManifestVersion;
use systemprompt_bridge::ids::{McpServerId, Sha256Digest, SkillId, SkillName};
use systemprompt_bridge::mcp_registry::normalize_key;
use systemprompt_bridge::sync::{SyncOptions, run_once};
use systemprompt_identifiers::HookId;
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::hooks::{HookCategory, HookEvent};
use systemprompt_models::plugin::PluginHooksRef;
use systemprompt_test_fixtures::unique_user_id;
use wiremock::matchers::{header, method, path, path_regex};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const PLUGIN_FILE_BODY: &[u8] = br#"{"name":"acme-plugin","version":"1.0.0"}"#;
const COMMONS_FILE_BODY: &[u8] = br#"{"name":"acme-commons","version":"1.0.0"}"#;

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn version() -> ManifestVersion {
    ManifestVersion::try_new("2026-05-01T12:00:00Z-deadbeef").unwrap()
}

fn skill(id: &str, body: &str) -> SkillEntry {
    SkillEntry {
        publication: None,
        id: SkillId::try_new(id).unwrap(),
        name: SkillName::try_new(id).unwrap(),
        description: format!("desc for {id}"),
        file_path: format!("{id}/SKILL.md"),
        tags: vec![],
        sha256: Sha256Digest::try_new("0".repeat(64)).unwrap(),
        instructions: Some(body.into()),
        source: None,
        hosts: Vec::new(),
        plugins: Vec::new(),
        frontmatter: None,
    }
}

fn agent(name: &str) -> AgentEntry {
    AgentEntry {
        id: AgentId::new(format!("a-{name}")),
        name: AgentName::try_new(name).expect("valid AgentName"),
        display_name: format!("Display {name}"),
        description: format!("agent {name}"),
        version: "1.0.0".into(),
        endpoint: "https://example.invalid/a".into(),
        enabled: true,
        is_default: false,
        is_primary: false,
        provider: None,
        model: None,
        mcp_servers: Default::default(),
        skills: Default::default(),
        tags: vec![],
        system_prompt: Some(format!("You are {name}.")),
        plugin: None,
        tools: Default::default(),
        eager: Default::default(),
    }
}

fn hook() -> HookEntry {
    HookEntry {
        id: HookId::new("hook-1"),
        name: "audit".into(),
        description: "audit hook".into(),
        version: "1.0.0".into(),
        event: HookEvent::PreToolUse,
        matcher: "*".into(),
        command: "echo hi".into(),
        is_async: false,
        timeout: None,
        category: HookCategory::Custom,
        tags: vec![],
        sha256: Sha256Digest::try_new("0".repeat(64)).unwrap(),
    }
}

fn mcp(name: &str, url: &str) -> ManagedMcpServer {
    ManagedMcpServer {
        id: systemprompt_identifiers::McpServerId::try_new(name).expect("valid McpServerId"),
        name: McpServerId::try_new(name).unwrap(),
        url: ValidatedUrl::try_new(url).unwrap(),
        transport: Some("http".into()),
        headers: None,
        oauth: None,
        tool_policy: None,
        toolsets: Vec::new(),
    }
}

fn plugin(id: &str, files: Vec<(&str, &[u8])>) -> PluginEntry {
    let plugin_files = files
        .iter()
        .map(|(p, bytes)| PluginFile {
            path: (*p).into(),
            sha256: Sha256Digest::try_new(sha_hex(bytes)).unwrap(),
            size: bytes.len() as u64,
        })
        .collect();
    PluginEntry {
        id: systemprompt_bridge::ids::PluginId::try_new(id).unwrap(),
        version: "1.0.0".into(),
        sha256: Sha256Digest::try_new("0".repeat(64)).unwrap(),
        files: plugin_files,
        hooks: PluginHooksRef::default(),
        publication: None,
    }
}

fn governance_plugin(id: &str, files: Vec<(&str, &[u8])>) -> PluginEntry {
    PluginEntry {
        hooks: PluginHooksRef {
            governance: true,
            comms: false,
            judge: false,
            include: vec![],
        },
        ..plugin(id, files)
    }
}

fn comms_plugin(id: &str, files: Vec<(&str, &[u8])>) -> PluginEntry {
    PluginEntry {
        hooks: PluginHooksRef {
            governance: true,
            comms: true,
            judge: false,
            include: vec![],
        },
        ..plugin(id, files)
    }
}

fn fresh_dir(label: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "bridge-sync-e2e-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn normalize_key_produces_router_slug() {
    assert_eq!(normalize_key("Primary MCP!"), "primary-mcp");
    assert_eq!(normalize_key("a__b"), "a__b");
    assert_eq!(normalize_key("---"), "mcp-server");
}

struct SandboxDirs {
    _temp: tempfile::TempDir,
    config_file: PathBuf,
    config_home: OsString,
    cache_home: OsString,
    data_home: OsString,
    state_home: OsString,
    home: OsString,
    system_org_plugins: OsString,
    org_plugins: PathBuf,
    metadata: PathBuf,
}

fn sandbox(gateway_uri: &str, pat_file: &Path, pubkey: Option<&str>) -> SandboxDirs {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    let config_home = base.join("config");
    let cache_home = base.join("cache");
    let data_home = base.join("data");
    let state_home = base.join("state");
    let home = base.join("home");
    for d in [&config_home, &cache_home, &data_home, &state_home, &home] {
        fs::create_dir_all(d).unwrap();
    }
    let org_plugins = data_home.join("Claude").join("org-plugins");
    fs::create_dir_all(&org_plugins).unwrap();

    let metadata = state_home.join("systemprompt-bridge").join("metadata");
    let config_file = config_home.join("systemprompt-bridge.toml");
    let mut toml = String::new();
    toml.push_str(&format!("gateway_url = \"{gateway_uri}\"\n"));
    toml.push_str("[pat]\nstore = \"file\"\n");
    fs::copy(pat_file, config_home.join("systemprompt-bridge.pat")).unwrap();
    if let Some(pk) = pubkey {
        toml.push_str("[sync.trust]\n");
        toml.push_str(&format!(
            "gateway = \"{gateway_uri}\"\nsource = \"operator\"\nkey = \"{pk}\"\n"
        ));
    }
    fs::write(&config_file, toml).unwrap();

    SandboxDirs {
        config_file: config_file.clone(),
        config_home: config_home.into(),
        cache_home: cache_home.into(),
        data_home: data_home.into(),
        state_home: state_home.into(),
        home: home.into(),
        system_org_plugins: crate::unwritable_system_org_plugins(base),
        metadata,
        org_plugins,
        _temp: temp,
    }
}

fn manifest_json(m: &SignedManifest) -> serde_json::Value {
    serde_json::json!({
        "payload": serde_json::to_string(m).unwrap(),
        "signature": "",
    })
}

fn with_sandbox<F>(
    dirs: &SandboxDirs,
    body: F,
) -> Result<systemprompt_bridge::sync::SyncSummary, String>
where
    F: FnOnce() -> Result<systemprompt_bridge::sync::SyncSummary, String>,
{
    let config_file_os: OsString = dirs.config_file.clone().into();
    temp_env::with_vars(
        [
            ("SP_BRIDGE_CONFIG", Some(&config_file_os)),
            ("XDG_CONFIG_HOME", Some(&dirs.config_home)),
            ("XDG_CACHE_HOME", Some(&dirs.cache_home)),
            ("XDG_DATA_HOME", Some(&dirs.data_home)),
            ("XDG_STATE_HOME", Some(&dirs.state_home)),
            ("HOME", Some(&dirs.home)),
            (
                "SP_BRIDGE_ORG_PLUGINS_SYSTEM",
                Some(&dirs.system_org_plugins),
            ),
        ],
        body,
    )
}

fn setup_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap()
}

fn run_sync(dirs: &SandboxDirs) -> Result<systemprompt_bridge::sync::SyncSummary, String> {
    with_sandbox(dirs, || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run_once(
                &bridge(),
                &SyncOptions {
                    allow_unsigned: true,
                    force_replay: true,
                    allow_tofu: true,
                    ..SyncOptions::default()
                },
            ))
            .map_err(|e| e.to_string())
    })
}

fn pat_mock() -> Mock {
    Mock::given(method("POST"))
        .and(path("/v1/auth/bridge/pat"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "token": "test-bearer-token",
            "ttl": 3600,
        })))
}

#[test]
fn run_once_applies_full_manifest_end_to_end() {
    let rt = setup_runtime();
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        crate::mount_profile(&server).await;

        let user_id = unique_user_id("apply");
        let m = SignedManifest {
            min_schema_version: MANIFEST_SCHEMA_VERSION,
            min_bridge_version: None,
            manifest_version: version(),
            issued_at: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
                .expect("rfc3339")
                .with_timezone(&chrono::Utc),
            not_before: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
                .expect("rfc3339")
                .with_timezone(&chrono::Utc),
            user_id: user_id.clone(),
            tenant_id: None,
            user: Some(UserInfo {
                id: user_id,
                name: "alice".into(),
                email: "alice@example.com".into(),
                display_name: Some("Alice".into()),
                roles: vec!["admin".into()],
            }),
            plugins: vec![
                plugin(
                    "acme-plugin",
                    vec![(".claude-plugin/plugin.json", PLUGIN_FILE_BODY)],
                ),
                governance_plugin(
                    "acme-commons",
                    vec![(".claude-plugin/plugin.json", COMMONS_FILE_BODY)],
                ),
            ],
            skills: vec![skill("research", "# Research\n")],
            rules: vec![],
            agents: vec![agent("triage")],
            hooks: vec![hook()],
            managed_mcp_servers: vec![mcp("Primary MCP", "http://127.0.0.1:9911/mcp")],
            revocations: vec![],
            members: None,
            enabled_hosts: vec![HostKind::ClaudeCode.id()],
            host_model_protocols: Default::default(),
            host_extensions: Default::default(),
            artifacts: vec![],
            allow_claude_ai_connectors: false,
            desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
            auto_update: Default::default(),
            diagnostics: Vec::new(),
            marketplaces: Vec::new(),
            allow_user_disable: false,
            branding: None,
            bridge_versions: None,
        };

        pat_mock().mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(&m)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(
                "/v1/bridge/plugins/acme-plugin/.claude-plugin/plugin.json",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(PLUGIN_FILE_BODY.to_vec()))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path(
                "/v1/bridge/plugins/acme-commons/.claude-plugin/plugin.json",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(COMMONS_FILE_BODY.to_vec()))
            .mount(&server)
            .await;

        let pat_dir = fresh_dir("pat");
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();

        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let _ = (&server, &pat_dir);

    let org_plugins = dirs.org_plugins.clone();
    let summary = run_sync(&dirs).expect("run_once should succeed");

    assert_eq!(summary.plugin_count, 2);
    assert_eq!(
        summary.skill_count, 0,
        "skill_count reports skills the plugin bundles install, not the manifest list"
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| d.contains("plugin bundles install only 0")),
        "a manifest listing skills no bundle delivers carries a diagnostic: {:?}",
        summary.diagnostics
    );
    assert_eq!(summary.agent_count, 1);
    assert_eq!(summary.hook_count, 1);
    assert_eq!(summary.mcp_count, 1);
    assert_eq!(
        summary.installed,
        vec!["acme-plugin".to_string(), "acme-commons".to_string()]
    );
    assert!(summary.removed.is_empty());
    assert!(summary.malformed.is_empty());
    assert_eq!(summary.identity, "alice@example.com");

    let fetched = org_plugins
        .join("acme-plugin")
        .join(".claude-plugin")
        .join("plugin.json");
    assert!(
        fetched.is_file(),
        "plugin file not materialised at {fetched:?}"
    );
    let fetched_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&fetched).unwrap()).unwrap();
    assert_eq!(fetched_json["name"], "acme-plugin");
    assert_eq!(fetched_json["hooks"], "./hooks/hooks.json");
    assert_eq!(
        fetched_json["installationPreference"], "required",
        "each synced plugin.json must carry the managed installationPreference"
    );
    let hooks_path = org_plugins
        .join("acme-plugin")
        .join("hooks")
        .join("hooks.json");
    assert!(hooks_path.is_file(), "per-plugin hooks.json missing");

    let hooks_json: serde_json::Value =
        serde_json::from_slice(&fs::read(&hooks_path).unwrap()).unwrap();
    assert_eq!(
        hooks_json["hooks"],
        serde_json::json!({}),
        "a plugin that does not own hooks must emit an empty hooks map, not the \
         governance hooks — they run session-globally and would fire once per plugin"
    );

    let owner_hooks: serde_json::Value = serde_json::from_slice(
        &fs::read(
            org_plugins
                .join("acme-commons")
                .join("hooks")
                .join("hooks.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let pre_tool_use = &owner_hooks["hooks"]["PreToolUse"];
    assert_eq!(
        pre_tool_use.as_array().map(Vec::len),
        Some(1),
        "the governance owner must carry exactly one PreToolUse matcher group"
    );
    let govern = &pre_tool_use[0]["hooks"][0];
    assert_eq!(govern["type"], "http");
    assert!(
        govern["url"]
            .as_str()
            .unwrap()
            .contains("/api/public/hooks/govern?plugin_id=acme-commons"),
        "govern hook must point at the loopback govern endpoint, got {:?}",
        govern["url"]
    );
    assert!(
        govern["headers"]["Authorization"]
            .as_str()
            .unwrap()
            .starts_with("Bearer "),
        "govern hook must carry the loopback bearer"
    );

    assert!(
        !org_plugins.join("systemprompt-managed").exists(),
        "the legacy aggregate plugin must never be written"
    );

    assert!(summary.one_line().contains("sync ok"));
}

#[test]
fn run_once_empty_manifest_writes_no_plugins() {
    let rt = setup_runtime();
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        crate::mount_profile(&server).await;

        let m = SignedManifest {
            min_schema_version: MANIFEST_SCHEMA_VERSION,
            min_bridge_version: None,
            manifest_version: version(),
            issued_at: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
                .expect("rfc3339")
                .with_timezone(&chrono::Utc),
            not_before: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
                .expect("rfc3339")
                .with_timezone(&chrono::Utc),
            user_id: unique_user_id("apply"),
            tenant_id: None,
            user: None,
            plugins: vec![],
            skills: vec![],
            rules: vec![],
            agents: vec![],
            hooks: vec![],
            managed_mcp_servers: vec![],
            revocations: vec![],
            members: None,
            enabled_hosts: vec![HostKind::ClaudeCode.id()],
            host_model_protocols: Default::default(),
            host_extensions: Default::default(),
            artifacts: vec![],
            allow_claude_ai_connectors: false,
            desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
            auto_update: Default::default(),
            diagnostics: Vec::new(),
            marketplaces: Vec::new(),
            allow_user_disable: false,
            branding: None,
            bridge_versions: None,
        };

        pat_mock().mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(&m)))
            .mount(&server)
            .await;

        let pat_dir = fresh_dir("pat-empty");
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();

        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let _ = (&server, &pat_dir);

    let org_plugins = dirs.org_plugins.clone();
    let summary = run_sync(&dirs).expect("empty manifest applies cleanly");

    assert_eq!(summary.plugin_count, 0);
    assert_eq!(summary.skill_count, 0);
    assert!(summary.installed.is_empty());
    assert!(
        !org_plugins.join("systemprompt-managed").exists(),
        "the legacy aggregate plugin must not exist for an empty manifest"
    );
}

#[test]
fn run_once_surfaces_plugin_file_404_as_apply_failure() {
    let rt = setup_runtime();
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        crate::mount_profile(&server).await;

        let m = SignedManifest {
            min_schema_version: MANIFEST_SCHEMA_VERSION,
            min_bridge_version: None,
            manifest_version: version(),
            issued_at: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
                .expect("rfc3339")
                .with_timezone(&chrono::Utc),
            not_before: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
                .expect("rfc3339")
                .with_timezone(&chrono::Utc),
            user_id: unique_user_id("apply"),
            tenant_id: None,
            user: None,
            plugins: vec![plugin("ghost", vec![("missing.json", PLUGIN_FILE_BODY)])],
            skills: vec![],
            rules: vec![],
            agents: vec![],
            hooks: vec![],
            managed_mcp_servers: vec![],
            revocations: vec![],
            members: None,
            enabled_hosts: vec![],
            host_model_protocols: Default::default(),
            host_extensions: Default::default(),
            artifacts: vec![],
            allow_claude_ai_connectors: false,
            desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
            auto_update: Default::default(),
            diagnostics: Vec::new(),
            marketplaces: Vec::new(),
            allow_user_disable: false,
            branding: None,
            bridge_versions: None,
        };

        pat_mock().mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(&m)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path_regex(r"^/v1/bridge/plugins/.*"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;

        let pat_dir = fresh_dir("pat-404");
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();

        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let _ = (&server, &pat_dir);

    let result = run_sync(&dirs);

    let err = result.expect_err("missing plugin file must fail the sync");
    assert!(
        err.to_lowercase().contains("apply") || err.contains("404") || err.contains("plugin"),
        "unexpected error surface: {err}"
    );
}

fn manifest_with(servers: Vec<ManagedMcpServer>, enabled_hosts: Vec<HostKind>) -> SignedManifest {
    SignedManifest {
        min_schema_version: MANIFEST_SCHEMA_VERSION,
        min_bridge_version: None,
        manifest_version: version(),
        issued_at: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        not_before: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        user_id: unique_user_id("apply"),
        tenant_id: None,
        user: None,
        plugins: vec![],
        skills: vec![],
        rules: vec![],
        agents: vec![],
        hooks: vec![],
        managed_mcp_servers: servers,
        revocations: vec![],
        members: None,
        enabled_hosts: enabled_hosts.into_iter().map(HostKind::id).collect(),
        host_model_protocols: Default::default(),
        host_extensions: Default::default(),
        artifacts: vec![],
        allow_claude_ai_connectors: false,
        desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
        auto_update: Default::default(),
        diagnostics: Vec::new(),
        marketplaces: Vec::new(),
        allow_user_disable: false,
        branding: None,
        bridge_versions: None,
    }
}

fn serve(m: &SignedManifest, label: &str) -> (MockServer, SandboxDirs, PathBuf) {
    let rt = setup_runtime();
    rt.block_on(async {
        let server = MockServer::start().await;
        crate::mount_profile(&server).await;
        pat_mock().mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(m)))
            .mount(&server)
            .await;
        let pat_dir = fresh_dir(label);
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();
        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    })
}

fn written_servers(dirs: &SandboxDirs) -> Vec<serde_json::Value> {
    let raw = fs::read_to_string(dirs.metadata.join("mcp-servers.json"))
        .expect("apply writes the MCP fragment");
    let fragment: serde_json::Value = serde_json::from_str(&raw).expect("MCP fragment is JSON");
    fragment["servers"]
        .as_array()
        .cloned()
        .expect("MCP fragment carries a servers array")
}

#[test]
fn a_loopback_mcp_url_is_rewritten_to_the_gateway_host() {
    let m = manifest_with(
        vec![
            mcp("Loopback MCP", "http://localhost:9911/mcp"),
            mcp("Remote MCP", "https://remote.invalid/mcp"),
        ],
        vec![],
    );
    let (server, dirs, pat_dir) = serve(&m, "pat-rewrite");
    let gateway_uri = server.uri();
    let summary = run_sync(&dirs).expect("sync applies");
    assert_eq!(summary.mcp_count, 2);

    let written = written_servers(&dirs);
    let loopback = written
        .iter()
        .find(|s| s["name"] == "Loopback MCP")
        .expect("loopback server written");
    assert_eq!(
        loopback["url"].as_str().expect("url"),
        format!("{gateway_uri}/mcp"),
        "a localhost MCP URL is rehomed onto the gateway origin"
    );
    let remote = written
        .iter()
        .find(|s| s["name"] == "Remote MCP")
        .expect("remote server written");
    assert_eq!(
        remote["url"].as_str(),
        Some("https://remote.invalid/mcp"),
        "a non-loopback URL is left alone"
    );
    let _ = (&server, &pat_dir);
}

#[test]
fn a_manifest_without_a_user_writes_a_null_user_fragment() {
    let m = manifest_with(vec![], vec![]);
    let (server, dirs, pat_dir) = serve(&m, "pat-nulluser");
    run_sync(&dirs).expect("sync applies");
    assert_eq!(
        fs::read_to_string(dirs.metadata.join("user.json")).expect("user fragment written"),
        "null",
        "an absent user is recorded explicitly, not omitted"
    );
    let _ = (&server, &pat_dir);
}

#[test]
fn an_enabled_host_with_nothing_installed_is_a_no_op() {
    let enabled = manifest_with(vec![], vec![HostKind::ClaudeDesktop]);
    let (server, dirs, pat_dir) = serve(&enabled, "pat-hosts");
    let summary = run_sync(&dirs).expect("sync applies");
    assert!(
        summary.one_line().contains("sync ok"),
        "an enabled host with no Claude Desktop install is a no-op, not a failure: {}",
        summary.one_line()
    );
    let _ = (&server, &pat_dir);
}

struct Bundle {
    server: MockServer,
    dirs: SandboxDirs,
    pat_dir: PathBuf,
}

fn serve_plugins(m: &SignedManifest, files: &[(&str, &str, &[u8])], label: &str) -> Bundle {
    serve_plugins_probed(m, files, label, None)
}

#[derive(Clone)]
struct InFlightProbe {
    hold: Duration,
    arrivals: Arc<Mutex<Vec<Instant>>>,
    peak: Arc<Mutex<usize>>,
}

impl InFlightProbe {
    fn new(hold: Duration) -> Self {
        Self {
            hold,
            arrivals: Arc::new(Mutex::new(Vec::new())),
            peak: Arc::new(Mutex::new(0)),
        }
    }

    fn peak(&self) -> usize {
        *self.peak.lock().unwrap()
    }

    fn arrivals(&self) -> usize {
        self.arrivals.lock().unwrap().len()
    }
}

struct ProbedFile {
    bytes: Vec<u8>,
    probe: InFlightProbe,
}

impl Respond for ProbedFile {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        let now = Instant::now();
        let mut arrivals = self.probe.arrivals.lock().unwrap();
        let in_flight = 1 + arrivals
            .iter()
            .filter(|t| now.duration_since(**t) < self.probe.hold)
            .count();
        arrivals.push(now);
        let mut peak = self.probe.peak.lock().unwrap();
        *peak = (*peak).max(in_flight);
        ResponseTemplate::new(200)
            .set_body_bytes(self.bytes.clone())
            .set_delay(self.probe.hold)
    }
}

fn serve_plugins_probed(
    m: &SignedManifest,
    files: &[(&str, &str, &[u8])],
    label: &str,
    probe: Option<&InFlightProbe>,
) -> Bundle {
    let rt = setup_runtime();
    let owned: Vec<(String, String, Vec<u8>)> = files
        .iter()
        .map(|(p, f, b)| ((*p).to_owned(), (*f).to_owned(), (*b).to_vec()))
        .collect();
    rt.block_on(async {
        let server = MockServer::start().await;
        crate::mount_profile(&server).await;
        pat_mock().mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(m)))
            .mount(&server)
            .await;
        for (plugin_id, file_path, bytes) in owned {
            let file = Mock::given(method("GET"))
                .and(path(format!("/v1/bridge/plugins/{plugin_id}/{file_path}")));
            match probe {
                Some(probe) => file.respond_with(ProbedFile {
                    bytes,
                    probe: probe.clone(),
                }),
                None => file.respond_with(ResponseTemplate::new(200).set_body_bytes(bytes)),
            }
            .mount(&server)
            .await;
        }
        let pat_dir = fresh_dir(label);
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();
        let dirs = sandbox(&server.uri(), &pat_file, None);
        Bundle {
            server,
            dirs,
            pat_dir,
        }
    })
}

fn manifest_of(plugins: Vec<PluginEntry>, hooks: Vec<HookEntry>) -> SignedManifest {
    SignedManifest {
        min_schema_version: MANIFEST_SCHEMA_VERSION,
        min_bridge_version: None,
        manifest_version: version(),
        issued_at: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        not_before: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        user_id: unique_user_id("apply"),
        tenant_id: None,
        user: None,
        plugins,
        skills: vec![],
        rules: vec![],
        agents: vec![],
        hooks,
        managed_mcp_servers: vec![],
        revocations: vec![],
        members: None,
        enabled_hosts: vec![],
        host_model_protocols: Default::default(),
        host_extensions: Default::default(),
        artifacts: vec![],
        allow_claude_ai_connectors: false,
        desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
        auto_update: Default::default(),
        diagnostics: Vec::new(),
        marketplaces: Vec::new(),
        allow_user_disable: false,
        branding: None,
        bridge_versions: None,
    }
}

fn hooks_json_of(dirs: &SandboxDirs, plugin_id: &str) -> serde_json::Value {
    let raw = fs::read(
        dirs.org_plugins
            .join(plugin_id)
            .join("hooks")
            .join("hooks.json"),
    )
    .expect("hooks.json written");
    serde_json::from_slice(&raw).expect("hooks.json is JSON")
}

fn plugin_with_include(id: &str, include: Vec<String>) -> PluginEntry {
    PluginEntry {
        hooks: PluginHooksRef {
            governance: false,
            comms: false,
            judge: false,
            include,
        },
        ..plugin(id, vec![(".claude-plugin/plugin.json", PLUGIN_FILE_BODY)])
    }
}

#[test]
fn an_included_hook_is_materialised_as_a_user_command_entry() {
    let m = manifest_of(
        vec![plugin_with_include(
            "acme-plugin",
            vec!["hook-1".to_owned()],
        )],
        vec![hook()],
    );
    let b = serve_plugins(
        &m,
        &[(
            "acme-plugin",
            ".claude-plugin/plugin.json",
            PLUGIN_FILE_BODY,
        )],
        "pat-include",
    );
    run_sync(&b.dirs).expect("sync applies");

    let hooks = hooks_json_of(&b.dirs, "acme-plugin");
    let group = &hooks["hooks"]["PreToolUse"];
    assert_eq!(
        group.as_array().map(Vec::len),
        Some(1),
        "the included hook lands under its own event: {hooks}"
    );
    let entry = &group[0]["hooks"][0];
    assert_eq!(entry["type"], "command");
    assert_eq!(entry["command"], "echo hi");
    assert_eq!(entry["event"], "PreToolUse");
    assert!(
        entry.get("timeout").is_none(),
        "no authored timeout leaves Claude Code's per-event default: {hooks}"
    );
    assert_eq!(group[0]["matcher"], "*");
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn an_authored_hook_timeout_reaches_the_written_hooks_json() {
    let m = manifest_of(
        vec![plugin_with_include(
            "acme-plugin",
            vec!["hook-1".to_owned()],
        )],
        vec![HookEntry {
            timeout: Some(30),
            ..hook()
        }],
    );
    let b = serve_plugins(
        &m,
        &[(
            "acme-plugin",
            ".claude-plugin/plugin.json",
            PLUGIN_FILE_BODY,
        )],
        "pat-include-timeout",
    );
    run_sync(&b.dirs).expect("sync applies");

    let hooks = hooks_json_of(&b.dirs, "acme-plugin");
    let entry = &hooks["hooks"]["PreToolUse"][0]["hooks"][0];
    assert_eq!(entry["type"], "command", "{hooks}");
    assert_eq!(entry["timeout"], 30, "{hooks}");
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn the_comms_drain_hooks_are_installed_only_when_the_owner_opts_in() {
    for (label, entry, expected) in [
        (
            "pat-comms-off",
            governance_plugin(
                "acme-commons",
                vec![(".claude-plugin/plugin.json", COMMONS_FILE_BODY)],
            ),
            false,
        ),
        (
            "pat-comms-on",
            comms_plugin(
                "acme-commons",
                vec![(".claude-plugin/plugin.json", COMMONS_FILE_BODY)],
            ),
            true,
        ),
    ] {
        let m = manifest_of(vec![entry], vec![]);
        let b = serve_plugins(
            &m,
            &[(
                "acme-commons",
                ".claude-plugin/plugin.json",
                COMMONS_FILE_BODY,
            )],
            label,
        );
        run_sync(&b.dirs).expect("sync applies");

        let hooks = hooks_json_of(&b.dirs, "acme-commons");
        assert!(
            hooks["hooks"]["PreToolUse"].is_array(),
            "the governance owner always carries the govern hook: {hooks}"
        );
        for event in ["UserPromptSubmit", "Stop"] {
            let present = hooks["hooks"][event].as_array().is_some_and(|groups| {
                groups.iter().any(|g| {
                    g["hooks"].as_array().is_some_and(|hs| {
                        hs.iter().any(|h| {
                            h["command"]
                                .as_str()
                                .is_some_and(|c| c.contains("comms-drain"))
                        })
                    })
                })
            });
            assert_eq!(
                present, expected,
                "{label}: {event} comms-drain hook presence must follow hooks.comms: {hooks}"
            );
        }
        let _ = (&b.server, &b.pat_dir);
    }
}

#[test]
fn a_hook_id_that_is_not_in_the_manifest_is_skipped_rather_than_failing_the_sync() {
    let m = manifest_of(
        vec![plugin_with_include(
            "acme-plugin",
            vec!["no-such-hook".to_owned()],
        )],
        vec![hook()],
    );
    let b = serve_plugins(
        &m,
        &[(
            "acme-plugin",
            ".claude-plugin/plugin.json",
            PLUGIN_FILE_BODY,
        )],
        "pat-missing-hook",
    );
    let summary = run_sync(&b.dirs).expect("a dangling hook reference is not fatal");
    assert_eq!(summary.plugin_count, 1);
    assert_eq!(
        hooks_json_of(&b.dirs, "acme-plugin")["hooks"],
        serde_json::json!({}),
        "an unresolvable hook id contributes nothing"
    );
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn a_second_sync_reports_the_plugin_as_updated_and_prunes_the_one_that_left() {
    let both = manifest_of(
        vec![
            plugin(
                "acme-plugin",
                vec![(".claude-plugin/plugin.json", PLUGIN_FILE_BODY)],
            ),
            plugin(
                "acme-commons",
                vec![(".claude-plugin/plugin.json", COMMONS_FILE_BODY)],
            ),
        ],
        vec![],
    );
    let b = serve_plugins(
        &both,
        &[
            (
                "acme-plugin",
                ".claude-plugin/plugin.json",
                PLUGIN_FILE_BODY,
            ),
            (
                "acme-commons",
                ".claude-plugin/plugin.json",
                COMMONS_FILE_BODY,
            ),
        ],
        "pat-updated",
    );
    let first = run_sync(&b.dirs).expect("first sync");
    assert_eq!(first.installed.len(), 2);
    assert!(first.removed.is_empty());

    let second = run_sync(&b.dirs).expect("second sync");
    assert!(
        second.installed.is_empty(),
        "a re-sync of the same plugins is an update, not an install: {:?}",
        second.installed
    );
    assert_eq!(second.removed.len(), 0);

    let only_one = manifest_of(
        vec![plugin(
            "acme-plugin",
            vec![(".claude-plugin/plugin.json", PLUGIN_FILE_BODY)],
        )],
        vec![],
    );
    let c = serve_plugins(
        &only_one,
        &[(
            "acme-plugin",
            ".claude-plugin/plugin.json",
            PLUGIN_FILE_BODY,
        )],
        "pat-updated-2",
    );
    fs::create_dir_all(c.dirs.org_plugins.join("acme-commons")).unwrap();
    fs::create_dir_all(c.dirs.org_plugins.join(".dot-dir")).unwrap();
    let pruned = run_sync(&c.dirs).expect("third sync");
    assert_eq!(
        pruned.removed,
        vec!["acme-commons".to_owned()],
        "a plugin dropped from the manifest is removed from disk"
    );
    assert!(
        c.dirs.org_plugins.join(".dot-dir").exists(),
        "dot-prefixed dirs are not plugin dirs and must survive"
    );
    let _ = (&b.server, &b.pat_dir, &c.server, &c.pat_dir);
}

#[test]
fn a_plugin_without_its_manifest_file_is_reported_as_malformed() {
    let m = manifest_of(
        vec![plugin("acme-plugin", vec![("README.md", PLUGIN_FILE_BODY)])],
        vec![],
    );
    let b = serve_plugins(
        &m,
        &[("acme-plugin", "README.md", PLUGIN_FILE_BODY)],
        "pat-malformed",
    );
    let error = run_sync(&b.dirs).expect_err("malformed installation must be partial");
    assert!(
        error.contains("sync PARTIAL") && error.contains("acme-plugin"),
        "{error}"
    );
    let recorded = partial_sentinel(&b.dirs);
    assert_eq!(recorded.malformed_plugins, vec!["acme-plugin".to_owned()]);
    let _ = (&b.server, &b.pat_dir);
}

// Why: a partial apply still records what landed — the operator's health
// page and the auto-update policy read the sentinel — but the replay
// checkpoint stays where it was, so the same manifest can be retried.
fn partial_sentinel(dirs: &SandboxDirs) -> systemprompt_bridge::sync::LastSyncState {
    let raw = fs::read_to_string(dirs.metadata.join("last-sync.json"))
        .expect("a partial application still records the sentinel");
    let recorded: systemprompt_bridge::sync::LastSyncState =
        serde_json::from_str(&raw).expect("sentinel parses");
    assert!(recorded.is_partial(), "the record says it is partial");
    assert_eq!(
        recorded.manifest_version, None,
        "partial application must not advance replay state"
    );
    recorded
}

#[test]
fn a_plugin_manifest_that_is_not_a_json_object_is_delivered_verbatim_and_reported() {
    const ARRAY_BODY: &[u8] = br#"["not","an","object"]"#;
    let m = manifest_of(
        vec![plugin(
            "acme-plugin",
            vec![(".claude-plugin/plugin.json", ARRAY_BODY)],
        )],
        vec![],
    );
    let b = serve_plugins(
        &m,
        &[("acme-plugin", ".claude-plugin/plugin.json", ARRAY_BODY)],
        "pat-malformed-shape",
    );
    let error = run_sync(&b.dirs).expect_err("a malformed manifest is a partial outcome");
    assert!(
        error.contains("sync PARTIAL") && error.contains("acme-plugin"),
        "{error}"
    );
    let manifest = b
        .dirs
        .org_plugins
        .join("acme-plugin")
        .join(".claude-plugin")
        .join("plugin.json");
    assert_eq!(
        fs::read(&manifest).expect("the plugin is promoted despite its manifest"),
        ARRAY_BODY,
        "a manifest that cannot be stamped is delivered verbatim"
    );
    let recorded = partial_sentinel(&b.dirs);
    assert_eq!(recorded.malformed_plugins, vec!["acme-plugin".to_owned()]);
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn a_bundled_mcp_file_is_recorded_then_stripped_from_the_plugin_dir() {
    const MCP_BODY: &[u8] = br#"{"mcpServers":{"salesforce":{"url":"http://x"},"jira":{}}}"#;
    let m = manifest_of(
        vec![plugin(
            "acme-plugin",
            vec![
                (".claude-plugin/plugin.json", PLUGIN_FILE_BODY),
                (".mcp.json", MCP_BODY),
            ],
        )],
        vec![],
    );
    let b = serve_plugins(
        &m,
        &[
            (
                "acme-plugin",
                ".claude-plugin/plugin.json",
                PLUGIN_FILE_BODY,
            ),
            ("acme-plugin", ".mcp.json", MCP_BODY),
        ],
        "pat-mcpfile",
    );
    run_sync(&b.dirs).expect("sync applies");
    assert!(
        !b.dirs
            .org_plugins
            .join("acme-plugin")
            .join(".mcp.json")
            .exists(),
        "the bundled .mcp.json must never reach the Cowork-visible tree"
    );
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn a_file_whose_body_does_not_match_its_digest_fails_the_sync() {
    let mut entry = plugin(
        "acme-plugin",
        vec![(".claude-plugin/plugin.json", PLUGIN_FILE_BODY)],
    );
    entry.files[0].sha256 = Sha256Digest::try_new("1".repeat(64)).unwrap();
    let m = manifest_of(vec![entry], vec![]);
    let b = serve_plugins(
        &m,
        &[(
            "acme-plugin",
            ".claude-plugin/plugin.json",
            PLUGIN_FILE_BODY,
        )],
        "pat-hash",
    );
    let err = run_sync(&b.dirs).expect_err("a digest mismatch must abort the apply");
    assert!(
        err.contains("acme-plugin/.claude-plugin/plugin.json"),
        "the failing file is named: {err}"
    );
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn a_plugin_with_many_files_is_fetched_concurrently_not_serially() {
    const FILES: usize = 8;
    const FETCH_CONCURRENCY: usize = 8;
    let bodies: Vec<(String, Vec<u8>)> = (0..FILES)
        .map(|i| {
            (
                format!("skills/s{i}/SKILL.md"),
                format!("body {i}").into_bytes(),
            )
        })
        .collect();
    let mut files: Vec<(&str, &[u8])> = vec![(".claude-plugin/plugin.json", PLUGIN_FILE_BODY)];
    files.extend(bodies.iter().map(|(p, b)| (p.as_str(), b.as_slice())));
    let m = manifest_of(vec![plugin("acme-plugin", files.clone())], vec![]);
    let served: Vec<(&str, &str, &[u8])> =
        files.iter().map(|(p, b)| ("acme-plugin", *p, *b)).collect();
    let probe = InFlightProbe::new(Duration::from_secs(2));
    let b = serve_plugins_probed(&m, &served, "pat-concurrent", Some(&probe));

    let summary = run_sync(&b.dirs).expect("sync succeeds");

    assert_eq!(probe.arrivals(), FILES + 1);
    assert_eq!(
        probe.peak(),
        FETCH_CONCURRENCY.min(FILES + 1),
        "requests held open at once while {} files were fetched",
        FILES + 1
    );
    assert_eq!(summary.installed, vec!["acme-plugin".to_owned()]);
    for (rel, body) in &bodies {
        let on_disk = fs::read(b.dirs.org_plugins.join("acme-plugin").join(rel)).unwrap();
        assert_eq!(&on_disk, body, "{rel}");
    }
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn a_traversing_file_path_is_refused_before_any_download() {
    let m = manifest_of(
        vec![plugin(
            "acme-plugin",
            vec![("../escape.json", PLUGIN_FILE_BODY)],
        )],
        vec![],
    );
    let b = serve_plugins(&m, &[], "pat-traversal");
    let err = run_sync(&b.dirs).expect_err("a traversing path must abort the apply");
    assert!(
        err.contains("escape.json"),
        "the unsafe path is named: {err}"
    );
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn an_already_managed_plugin_json_is_left_byte_identical() {
    const MANAGED: &[u8] =
        br#"{"name":"acme-plugin","hooks":"./hooks/hooks.json","installationPreference":"required"}"#;
    let m = manifest_of(
        vec![plugin(
            "acme-plugin",
            vec![(".claude-plugin/plugin.json", MANAGED)],
        )],
        vec![],
    );
    let b = serve_plugins(
        &m,
        &[("acme-plugin", ".claude-plugin/plugin.json", MANAGED)],
        "pat-managed",
    );
    run_sync(&b.dirs).expect("sync applies");
    let on_disk = fs::read(
        b.dirs
            .org_plugins
            .join("acme-plugin")
            .join(".claude-plugin")
            .join("plugin.json"),
    )
    .expect("plugin.json");
    assert_eq!(
        on_disk, MANAGED,
        "a plugin.json that already carries both managed fields is not rewritten"
    );
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn a_plugin_json_that_is_not_an_object_is_left_alone_and_reported_as_malformed() {
    const ARRAY: &[u8] = br#"["not","an","object"]"#;
    const BROKEN: &[u8] = b"{not json at all";
    let m = manifest_of(
        vec![
            plugin("acme-plugin", vec![(".claude-plugin/plugin.json", ARRAY)]),
            plugin("acme-commons", vec![(".claude-plugin/plugin.json", BROKEN)]),
        ],
        vec![],
    );
    let b = serve_plugins(
        &m,
        &[
            ("acme-plugin", ".claude-plugin/plugin.json", ARRAY),
            ("acme-commons", ".claude-plugin/plugin.json", BROKEN),
        ],
        "pat-shape",
    );
    let err = run_sync(&b.dirs).expect_err("an unreadable bundle manifest makes the sync partial");
    assert!(
        err.contains("PARTIAL")
            && err.contains("malformed")
            && err.contains("acme-plugin")
            && err.contains("acme-commons"),
        "both bundles are named as malformed rather than failing the whole apply: {err}"
    );
    for (id, expected) in [("acme-plugin", ARRAY), ("acme-commons", BROKEN)] {
        let on_disk = fs::read(
            b.dirs
                .org_plugins
                .join(id)
                .join(".claude-plugin")
                .join("plugin.json"),
        )
        .expect("plugin.json");
        assert_eq!(
            on_disk, expected,
            "{id}: a manifest the normaliser cannot understand is preserved verbatim"
        );
    }
    let _ = (&b.server, &b.pat_dir);
}

fn empty_manifest() -> SignedManifest {
    SignedManifest {
        min_schema_version: MANIFEST_SCHEMA_VERSION,
        min_bridge_version: None,
        manifest_version: version(),
        issued_at: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        not_before: chrono::DateTime::parse_from_rfc3339("2026-05-01T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        user_id: unique_user_id("apply"),
        tenant_id: None,
        user: None,
        plugins: vec![],
        skills: vec![],
        rules: vec![],
        agents: vec![],
        hooks: vec![],
        managed_mcp_servers: vec![],
        revocations: vec![],
        members: None,
        enabled_hosts: vec![HostKind::ClaudeCode.id()],
        host_model_protocols: Default::default(),
        host_extensions: Default::default(),
        artifacts: vec![],
        allow_claude_ai_connectors: false,
        desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
        auto_update: Default::default(),
        diagnostics: Vec::new(),
        marketplaces: Vec::new(),
        allow_user_disable: false,
        branding: None,
        bridge_versions: None,
    }
}

const STALE_TOKEN: &str = "stale-rejected-token";

fn seed_stale_cache(dirs: &SandboxDirs, gateway: &str) {
    let config_file_os: OsString = dirs.config_file.clone().into();
    temp_env::with_vars(
        [
            ("SP_BRIDGE_CONFIG", Some(&config_file_os)),
            ("XDG_CONFIG_HOME", Some(&dirs.config_home)),
            ("XDG_CACHE_HOME", Some(&dirs.cache_home)),
            ("XDG_DATA_HOME", Some(&dirs.data_home)),
            ("XDG_STATE_HOME", Some(&dirs.state_home)),
            ("HOME", Some(&dirs.home)),
        ],
        || {
            let url = systemprompt_identifiers::ValidatedUrl::try_new(gateway).unwrap();
            let cfg = systemprompt_bridge::config::load().unwrap();
            let binding =
                systemprompt_bridge::auth::cache::CredentialBinding::capture(&cfg).unwrap();
            systemprompt_bridge::auth::cache::write_bound(
                &cfg,
                &url,
                &systemprompt_bridge::gateway::types::HelperOutput {
                    token: systemprompt_bridge::ids::BearerToken::new(STALE_TOKEN),
                    ttl: 3600,
                    headers: std::collections::HashMap::new(),
                    device_token: None,
                },
                &binding,
            )
            .unwrap();
        },
    );
}

#[test]
fn a_rejected_cached_token_is_discarded_and_sync_recovers_on_a_fresh_mint() {
    let rt = setup_runtime();
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        crate::mount_profile(&server).await;
        let m = empty_manifest();

        pat_mock().mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .and(header("authorization", format!("Bearer {STALE_TOKEN}")))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .and(header("authorization", "Bearer test-bearer-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(&m)))
            .mount(&server)
            .await;

        let pat_dir = fresh_dir("pat-401-recover");
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();

        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let _ = (&server, &pat_dir);

    seed_stale_cache(&dirs, &server.uri());
    let summary = run_sync(&dirs).expect("a rejected cached token must not wedge sync");
    assert_eq!(summary.plugin_count, 0);

    let sent = rt.block_on(server.received_requests()).unwrap_or_default();
    let bearers: Vec<String> = sent
        .iter()
        .filter(|r| r.url.path() == "/v1/bridge/manifest")
        .filter_map(|r| r.headers.get("authorization"))
        .filter_map(|v| v.to_str().ok().map(str::to_owned))
        .collect();
    assert_eq!(
        bearers,
        vec![
            format!("Bearer {STALE_TOKEN}"),
            "Bearer test-bearer-token".to_owned()
        ],
        "the stale token must actually be tried and rejected first, or this test \
         passes without exercising the retry at all"
    );
}

#[test]
fn sync_fails_only_when_a_freshly_minted_token_is_also_rejected() {
    let rt = setup_runtime();
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        crate::mount_profile(&server).await;

        pat_mock().mount(&server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;

        let pat_dir = fresh_dir("pat-401-terminal");
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();

        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let _ = (&server, &pat_dir);

    seed_stale_cache(&dirs, &server.uri());
    let err = run_sync(&dirs).expect_err("a revoked credential must still surface");
    assert!(
        err.contains("rejected both the cached credential and a freshly minted replacement"),
        "the user is told a fresh credential was also refused: {err}"
    );
    assert!(
        err.contains("HTTP 401 from manifest"),
        "the status and endpoint are named: {err}"
    );
    assert!(
        err.contains(".pat"),
        "the PAT file the bridge actually read is named: {err}"
    );
}

fn bridge() -> std::sync::Arc<BridgeContext> {
    BridgeContext::start(ProxyMode::Attach, std::sync::Arc::new(|| None)).expect("runtime builds")
}

#[test]
fn an_ipv6_loopback_mcp_url_is_also_rehomed_onto_the_gateway() {
    let m = manifest_with(
        vec![
            mcp("V6 MCP", "http://[::1]:9911/mcp"),
            mcp("V4 MCP", "http://127.0.0.1:9912/mcp"),
        ],
        vec![],
    );
    let (server, dirs, pat_dir) = serve(&m, "pat-v6");
    let gateway_uri = server.uri();
    let summary = run_sync(&dirs).expect("sync applies");
    assert_eq!(summary.mcp_count, 2);

    let written = written_servers(&dirs);
    for name in ["V6 MCP", "V4 MCP"] {
        let entry = written
            .iter()
            .find(|s| s["name"] == name)
            .unwrap_or_else(|| panic!("{name} written"));
        assert_eq!(
            entry["url"].as_str().expect("url"),
            format!("{gateway_uri}/mcp"),
            "every loopback form is rehomed, not just the IPv4 literal ({name})"
        );
    }
    let _ = (&server, &pat_dir);
}

#[test]
fn cancelled_run_once_leaves_no_promoted_plugin_and_a_following_run_recovers_cleanly() {
    let manifest = manifest_of(
        vec![plugin(
            "acme-plugin",
            vec![(".claude-plugin/plugin.json", PLUGIN_FILE_BODY)],
        )],
        vec![],
    );
    let fixture = serve_plugins(
        &manifest,
        &[(
            "acme-plugin",
            ".claude-plugin/plugin.json",
            PLUGIN_FILE_BODY,
        )],
        "pat-cancel-recover",
    );
    let recovered = with_sandbox(&fixture.dirs, || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let cancelled_options = SyncOptions {
            allow_unsigned: true,
            force_replay: true,
            allow_tofu: true,
            ..SyncOptions::default()
        };
        cancelled_options.cancel.cancel();
        let cancelled = runtime.block_on(run_once(&bridge(), &cancelled_options));
        assert!(matches!(
            cancelled,
            Err(systemprompt_bridge::sync::SyncError::Cancelled { applied: 0 })
        ));
        assert!(
            !fixture.dirs.org_plugins.join("acme-plugin").exists(),
            "a cancelled staging pass must not promote a partial plugin"
        );
        let recovered = runtime.block_on(run_once(
            &bridge(),
            &SyncOptions {
                allow_unsigned: true,
                force_replay: true,
                allow_tofu: true,
                ..SyncOptions::default()
            },
        ));
        let summary = recovered
            .as_ref()
            .expect("a run after cancellation applies the complete plugin");
        assert_eq!(summary.installed, vec!["acme-plugin".to_owned()]);
        let recovered_manifest: serde_json::Value = serde_json::from_slice(
            &fs::read(
                fixture
                    .dirs
                    .org_plugins
                    .join("acme-plugin/.claude-plugin/plugin.json"),
            )
            .expect("the recovered plugin manifest is present"),
        )
        .expect("the recovered plugin manifest is JSON");
        assert_eq!(recovered_manifest["name"], "acme-plugin");
        assert_eq!(recovered_manifest["version"], "1.0.0");
        assert_eq!(recovered_manifest["hooks"], "./hooks/hooks.json");
        assert_eq!(recovered_manifest["installationPreference"], "required");
        assert!(
            !fixture
                .dirs
                .metadata
                .parent()
                .expect("metadata has a bridge state directory")
                .join("staging")
                .exists(),
            "the apply transaction removes its staging area after recovery"
        );
        recovered.map_err(|error| error.to_string())
    })
    .expect("the recovered sync succeeds");

    assert_eq!(recovered.installed, vec!["acme-plugin".to_owned()]);
}

const GEMINI_SURFACE_MODEL: &str = "gemini-2.5-pro";

async fn mount_profile_with_models(
    server: &MockServer,
    models: &[&str],
    default_model: Option<&str>,
) {
    Mock::given(method("GET"))
        .and(path("/v1/bridge/profile"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "inference_gateway_base_url": server.uri(),
            "auth_scheme": "bearer",
            "models": models.iter().copied().chain([GEMINI_SURFACE_MODEL]).collect::<Vec<_>>(),
            "default_model": default_model,
            "providers": [
                {
                    "name": "minimax",
                    "credential": "minimax",
                    "clients": ["claude"],
                    "configured": true,
                    "models": models
                },
                {
                    "name": "google",
                    "credential": "google",
                    "clients": ["gemini"],
                    "configured": true,
                    "models": [GEMINI_SURFACE_MODEL]
                }
            ]
        })))
        .mount(server)
        .await;
}

async fn remount_settings_gateway(
    server: &MockServer,
    manifest: &SignedManifest,
    models: &[&str],
    default_model: Option<&str>,
) {
    server.reset().await;
    mount_profile_with_models(server, models, default_model).await;
    pat_mock().mount(server).await;
    Mock::given(method("GET"))
        .and(path("/v1/bridge/manifest"))
        .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(manifest)))
        .mount(server)
        .await;
}

#[test]
fn model_picker_owned_rows_survive_restart_and_withdraw_without_touching_foreign_rows() {
    let rt = setup_runtime();
    let manifest = manifest_with(vec![], vec![HostKind::ClaudeCode]);
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        remount_settings_gateway(&server, &manifest, &["minimax-old", "claude-sonnet"], None).await;
        let pat_dir = fresh_dir("picker-owned-lifecycle");
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();
        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let settings = PathBuf::from(dirs.home.clone()).join(".claude/settings.json");
    with_sandbox(&dirs, || {
        assert_eq!(
            systemprompt_bridge::install::mdm::claude_code_settings::managed_settings_path(),
            Some(settings.clone()),
            "the fixture must never write Claude Code machine policy"
        );
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(
            &settings,
            serde_json::to_vec_pretty(&serde_json::json!({
                "apiKeyHelper": "foreign-helper",
                "modelPicker": {
                    "mode": "compact",
                    "options": [{"model": "local-foreign", "label": "Local foreign"}]
                }
            }))
            .unwrap(),
        )
        .unwrap();
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(run_once(
                &bridge(),
                &SyncOptions {
                    allow_unsigned: true,
                    force_replay: true,
                    allow_tofu: true,
                    ..SyncOptions::default()
                },
            ))
            .map_err(|error| error.to_string())
    })
    .expect("the initial catalog applies");
    let sidecar = dirs.metadata.join("claude-code-model-picker.json");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&sidecar).unwrap()).unwrap(),
        serde_json::json!(["minimax-old"]),
        "the durable ownership record excludes Claude's native catalog rows"
    );
    let installed: serde_json::Value =
        serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(installed["modelPicker"]["mode"], "compact");
    assert_eq!(
        installed["modelPicker"]["options"],
        serde_json::json!([
            {"model": "local-foreign", "label": "Local foreign"},
            {"model": "minimax-old", "label": "Minimax Old"}
        ])
    );

    rt.block_on(remount_settings_gateway(
        &server,
        &manifest,
        &["minimax-new"],
        None,
    ));
    fs::write(&sidecar, "{broken").unwrap();
    let error = run_sync(&dirs).expect_err("a corrupt ownership record must stop replacement");
    assert!(
        error.contains("model picker"),
        "unexpected diagnostic: {error}"
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&settings).unwrap()).unwrap()["modelPicker"]
            ["options"],
        installed["modelPicker"]["options"],
        "a failed ownership read must leave durable settings untouched"
    );

    fs::write(&sidecar, "[\"minimax-old\"]\n").unwrap();
    run_sync(&dirs).expect("repairing the sidecar makes the same sync retryable");
    let withdrawn: serde_json::Value =
        serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(
        withdrawn["modelPicker"]["options"],
        serde_json::json!([
            {"model": "local-foreign", "label": "Local foreign"},
            {"model": "minimax-new", "label": "Minimax New"}
        ]),
        "the old owned row is withdrawn while the foreign row survives"
    );
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&fs::read(&sidecar).unwrap()).unwrap(),
        serde_json::json!(["minimax-new"])
    );
    assert!(
        !withdrawn["modelPicker"]
            .to_string()
            .contains(GEMINI_SURFACE_MODEL),
        "a Gemini-surface provider never contributes a Claude Code picker row"
    );
    let _ = (&pat_dir, &server);
}

#[test]
fn sync_leaves_claude_code_settings_alone_when_the_manifest_does_not_enable_it() {
    let rt = setup_runtime();
    let manifest = manifest_with(vec![], vec![]);
    let (_server, dirs, _pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        remount_settings_gateway(
            &server,
            &manifest,
            &["minimax-default"],
            Some("minimax-default"),
        )
        .await;
        let pat_dir = tempfile::tempdir().unwrap();
        let pat_file = pat_dir.path().join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();
        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let settings = PathBuf::from(dirs.home.clone()).join(".claude/settings.json");
    fs::create_dir_all(settings.parent().expect("Claude settings parent")).unwrap();
    let original = serde_json::to_vec_pretty(&serde_json::json!({
        "apiKeyHelper": "foreign-helper",
        "theme": "dark",
    }))
    .unwrap();
    fs::write(&settings, &original).unwrap();

    run_sync(&dirs).expect("the sync completes");

    assert_eq!(
        fs::read(&settings).expect("read settings"),
        original,
        "a manifest without Claude Code seeds no model and rewrites nothing"
    );
}

#[test]
fn sync_seeds_a_gateway_default_without_overwriting_a_later_operator_choice() {
    let rt = setup_runtime();
    let manifest = manifest_with(vec![], vec![HostKind::ClaudeCode]);
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        remount_settings_gateway(
            &server,
            &manifest,
            &["minimax-default"],
            Some("minimax-default"),
        )
        .await;
        let pat_dir = tempfile::tempdir().unwrap();
        let pat_file = pat_dir.path().join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();
        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let settings = PathBuf::from(dirs.home.clone()).join(".claude/settings.json");
    fs::create_dir_all(settings.parent().expect("Claude settings parent")).unwrap();
    fs::write(
        &settings,
        serde_json::to_vec_pretty(&serde_json::json!({
            "apiKeyHelper": "foreign-helper",
            "theme": "dark",
        }))
        .unwrap(),
    )
    .unwrap();

    run_sync(&dirs).expect("the initial profile seeds its default");
    let mut seeded: serde_json::Value =
        serde_json::from_slice(&fs::read(&settings).expect("read seeded settings")).unwrap();
    assert_eq!(
        seeded["model"], "minimax-default",
        "the gateway default fills an empty Claude Code choice"
    );
    assert_eq!(seeded["theme"], "dark");

    seeded["model"] = serde_json::json!("operator-choice");
    fs::write(&settings, serde_json::to_vec_pretty(&seeded).unwrap()).unwrap();
    rt.block_on(remount_settings_gateway(
        &server,
        &manifest,
        &["minimax-next"],
        Some("minimax-next"),
    ));

    run_sync(&dirs).expect("the refreshed profile still applies");
    let after: serde_json::Value =
        serde_json::from_slice(&fs::read(&settings).expect("read refreshed settings")).unwrap();
    assert_eq!(
        after["model"], "operator-choice",
        "a later gateway default never overwrites the operator's Claude Code choice"
    );
    assert_eq!(
        after["modelPicker"]["options"],
        serde_json::json!([{"model": "minimax-next", "label": "Minimax Next"}]),
        "the second sync refreshed the profile-derived owned picker rows"
    );
    assert!(
        !after["modelPicker"]
            .to_string()
            .contains(GEMINI_SURFACE_MODEL),
        "a Gemini-surface provider never contributes a Claude Code picker row"
    );
    assert_eq!(
        after["theme"], "dark",
        "sync preserves unrelated settings while refreshing the owned picker"
    );
    let _ = (&server, &pat_dir);
}

#[test]
fn metadata_fragment_failure_keeps_promoted_plugin_retryable_and_repair_converges() {
    let manifest = manifest_of(
        vec![plugin(
            "metadata-recovery",
            vec![
                ("payload.txt", b"durable"),
                (".claude-plugin/plugin.json", PLUGIN_FILE_BODY),
            ],
        )],
        vec![],
    );
    let fixture = serve_plugins(
        &manifest,
        &[
            ("metadata-recovery", "payload.txt", b"durable"),
            (
                "metadata-recovery",
                ".claude-plugin/plugin.json",
                PLUGIN_FILE_BODY,
            ),
        ],
        "metadata-fragment-recovery",
    );
    fs::create_dir_all(&fixture.dirs.metadata).unwrap();
    let blocked = fixture.dirs.metadata.join("user.json");
    fs::create_dir(&blocked).unwrap();
    let foreign = fixture.dirs.metadata.join("operator-note");
    fs::write(&foreign, b"retain").unwrap();

    let error = run_sync(&fixture.dirs).expect_err("metadata fragment write must fail the sync");
    assert!(error.contains("user.json"), "{error}");
    assert_eq!(
        fs::read(
            fixture
                .dirs
                .org_plugins
                .join("metadata-recovery/payload.txt")
        )
        .unwrap(),
        b"durable",
        "plugin promotion precedes metadata publication and remains valid"
    );
    assert_eq!(fs::read(&foreign).unwrap(), b"retain");
    assert!(
        !fixture.dirs.metadata.join("last-sync.json").exists(),
        "publication failure does not claim that the manifest was delivered"
    );

    fs::remove_dir(&blocked).unwrap();
    let recovered = run_sync(&fixture.dirs).expect("repair retries the same manifest");
    assert!(
        recovered.installed.is_empty() && recovered.updated.is_empty(),
        "the already-promoted plugin is recognised by its stamp and not re-fetched: {:?} {:?}",
        recovered.installed,
        recovered.updated
    );
    assert_eq!(fs::read(&blocked).unwrap(), b"null");
    assert_eq!(fs::read(&foreign).unwrap(), b"retain");
    let final_state: systemprompt_bridge::sync::LastSyncState =
        serde_json::from_slice(&fs::read(fixture.dirs.metadata.join("last-sync.json")).unwrap())
            .unwrap();
    assert!(!final_state.is_partial());
    assert_eq!(
        final_state.manifest_version.as_ref(),
        Some(&manifest.manifest_version)
    );
}

#[derive(Clone)]
struct ReleasePluginFile {
    observed: std::sync::mpsc::SyncSender<()>,
    release: std::sync::Arc<std::sync::Mutex<Option<std::sync::mpsc::Receiver<()>>>>,
    bytes: Vec<u8>,
}
impl wiremock::Respond for ReleasePluginFile {
    fn respond(&self, _request: &wiremock::Request) -> ResponseTemplate {
        self.observed
            .send(())
            .expect("publish observed plugin request");
        self.release
            .lock()
            .unwrap()
            .take()
            .expect("single plugin response")
            .recv_timeout(Duration::from_secs(10))
            .expect("release plugin response");
        ResponseTemplate::new(200).set_body_bytes(self.bytes.clone())
    }
}

#[test]
fn gateway_switch_during_download_refuses_publication_and_original_gateway_retry_converges() {
    let manifest = manifest_of(
        vec![plugin(
            "superseded-plugin",
            vec![
                ("payload.txt", b"new-owned"),
                (".claude-plugin/plugin.json", PLUGIN_FILE_BODY),
            ],
        )],
        vec![],
    );
    let fixture = serve_plugins(
        &manifest,
        &[
            ("superseded-plugin", "payload.txt", b"new-owned"),
            (
                "superseded-plugin",
                ".claude-plugin/plugin.json",
                PLUGIN_FILE_BODY,
            ),
        ],
        "gateway-switch-apply",
    );
    let existing = fixture.dirs.org_plugins.join("stale-plugin/payload.txt");
    fs::create_dir_all(existing.parent().unwrap()).unwrap();
    fs::write(&existing, b"stale").unwrap();
    let (observed_tx, observed_rx) = std::sync::mpsc::sync_channel(1);
    let (release_tx, release_rx) = std::sync::mpsc::sync_channel(1);
    setup_runtime().block_on(async {
        Mock::given(method("GET"))
            .and(path("/v1/bridge/plugins/superseded-plugin/payload.txt"))
            .respond_with(ReleasePluginFile {
                observed: observed_tx,
                release: std::sync::Arc::new(std::sync::Mutex::new(Some(release_rx))),
                bytes: b"new-owned".to_vec(),
            })
            .with_priority(1)
            .expect(1)
            .mount(&fixture.server)
            .await;
    });

    std::thread::scope(|scope| {
        let run = scope.spawn(|| run_sync(&fixture.dirs));
        observed_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("plugin request observed");
        fs::write(
            &fixture.dirs.config_file,
            "gateway_url = 'https://replacement.invalid'\n[pat]\nstore = \"file\"\n",
        )
        .unwrap();
        release_tx.send(()).unwrap();
        let error = run
            .join()
            .expect("sync thread")
            .expect_err("gateway switch supersedes run");
        assert!(
            error.contains("superseded") && error.contains("replacement.invalid"),
            "{error}"
        );
    });
    assert!(!fixture.dirs.org_plugins.join("superseded-plugin").exists());
    assert_eq!(fs::read(&existing).unwrap(), b"stale");
    assert!(!fixture.dirs.metadata.join("user.json").exists());
    assert!(
        !fixture.dirs.metadata.join("last-sync.json").exists(),
        "a superseded run does not advance the delivery checkpoint"
    );
    let superseded_requests = setup_runtime().block_on(async {
        fixture
            .server
            .received_requests()
            .await
            .expect("record superseded gateway requests")
    });
    assert_eq!(
        superseded_requests
            .iter()
            .filter(|request| {
                request.url.path() == "/v1/bridge/plugins/superseded-plugin/payload.txt"
            })
            .count(),
        1,
        "the explicit download barrier was reached exactly once before reset"
    );

    fs::write(
        &fixture.dirs.config_file,
        format!(
            "gateway_url = {:?}\n[pat]\nstore = \"file\"\n",
            fixture.server.uri(),
        ),
    )
    .unwrap();
    setup_runtime().block_on(async {
        fixture.server.reset().await;
        crate::mount_profile(&fixture.server).await;
        pat_mock().mount(&fixture.server).await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/manifest"))
            .respond_with(ResponseTemplate::new(200).set_body_json(manifest_json(&manifest)))
            .mount(&fixture.server)
            .await;
        Mock::given(method("GET"))
            .and(path("/v1/bridge/plugins/superseded-plugin/payload.txt"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(b"new-owned".to_vec()))
            .expect(1)
            .mount(&fixture.server)
            .await;
        Mock::given(method("GET"))
            .and(path(
                "/v1/bridge/plugins/superseded-plugin/.claude-plugin/plugin.json",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(PLUGIN_FILE_BODY.to_vec()))
            .expect(1)
            .mount(&fixture.server)
            .await;
    });
    let recovered = run_sync(&fixture.dirs).expect("original gateway retry succeeds");
    assert!(
        recovered
            .installed
            .contains(&"superseded-plugin".to_owned())
    );
    assert_eq!(recovered.removed, vec!["stale-plugin".to_owned()]);
    assert_eq!(
        fs::read(
            fixture
                .dirs
                .org_plugins
                .join("superseded-plugin/payload.txt")
        )
        .unwrap(),
        b"new-owned"
    );
    assert!(
        !existing.exists(),
        "successful sync prunes stale managed plugins"
    );
    let final_state: systemprompt_bridge::sync::LastSyncState =
        serde_json::from_slice(&fs::read(fixture.dirs.metadata.join("last-sync.json")).unwrap())
            .unwrap();
    assert!(!final_state.is_partial());
    assert_eq!(
        final_state.manifest_version.as_ref(),
        Some(&manifest.manifest_version)
    );
}

#[test]
fn an_absolute_manifest_file_path_is_refused_without_touching_external_state() {
    let external = tempfile::tempdir().unwrap();
    let sentinel = external.path().join("operator-owned.json");
    fs::write(&sentinel, b"retain").unwrap();
    let absolute = external.path().join("escape.json");
    let absolute = absolute.to_string_lossy().into_owned();
    let m = manifest_of(
        vec![plugin(
            "acme-plugin",
            vec![(absolute.as_str(), PLUGIN_FILE_BODY)],
        )],
        vec![],
    );
    let b = serve_plugins(&m, &[], "pat-absolute-path");

    let err = run_sync(&b.dirs).expect_err("an absolute path must abort before file download");
    assert!(err.contains(&absolute), "the rejected path is named: {err}");
    assert!(!external.path().join("escape.json").exists());
    assert_eq!(fs::read(&sentinel).unwrap(), b"retain");
    let _ = (&b.server, &b.pat_dir);
}

#[test]
fn sync_routes_claude_code_rewrites_stale_values_and_preserves_foreign_keys() {
    let rt = setup_runtime();
    let manifest = manifest_with(vec![], vec![HostKind::ClaudeCode]);
    let (server, dirs, pat_dir) = rt.block_on(async {
        let server = MockServer::start().await;
        remount_settings_gateway(&server, &manifest, &["claude-sonnet"], None).await;
        let pat_dir = fresh_dir("claude-code-auto-enrol");
        let pat_file = pat_dir.join("pat.txt");
        fs::write(&pat_file, "sp-live-test-pat").unwrap();
        let dirs = sandbox(&server.uri(), &pat_file, None);
        (server, dirs, pat_dir)
    });
    let settings = PathBuf::from(dirs.home.clone()).join(".claude/settings.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(&settings, r#"{"theme": "dark"}"#).unwrap();

    run_sync(&dirs).expect("the first sync applies");
    let routed: serde_json::Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(routed["theme"], "dark", "a foreign key survives enrolment");
    assert!(
        routed["env"]["ANTHROPIC_BASE_URL"]
            .as_str()
            .is_some_and(|url| url.starts_with("http://127.0.0.1:")),
        "{routed}"
    );
    assert!(
        routed["apiKeyHelper"]
            .as_str()
            .is_some_and(|h| !h.is_empty()),
        "{routed}"
    );

    let mut customised = routed.clone();
    customised["env"]["ANTHROPIC_BASE_URL"] = "http://127.0.0.1:1".into();
    fs::write(&settings, serde_json::to_vec_pretty(&customised).unwrap()).unwrap();
    run_sync(&dirs).expect("the second sync applies");
    let after: serde_json::Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(
        after["env"]["ANTHROPIC_BASE_URL"], routed["env"]["ANTHROPIC_BASE_URL"],
        "a base URL naming another port is stale and is rewritten to this bridge's"
    );
    assert_eq!(after["theme"], "dark", "a foreign key survives the rewrite");

    let before = fs::read(&settings).unwrap();
    run_sync(&dirs).expect("the third sync applies");
    assert_eq!(
        fs::read(&settings).unwrap(),
        before,
        "settings that already route are not rewritten"
    );
    let _ = (&pat_dir, &server);
}

fn plugin_archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (rel, bytes) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append_data(&mut header, rel, *bytes).unwrap();
    }
    let tar = builder.into_inner().unwrap();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    std::io::Write::write_all(&mut gz, &tar).unwrap();
    gz.finish().unwrap()
}

fn plugin_requests(server: &MockServer) -> usize {
    setup_runtime()
        .block_on(server.received_requests())
        .unwrap_or_default()
        .iter()
        .filter(|r| r.url.path().starts_with("/v1/bridge/plugins/"))
        .count()
}

#[test]
fn a_plugin_archive_is_preferred_and_an_unchanged_plugin_is_not_refetched() {
    let files: Vec<(&str, &[u8])> = vec![
        (".claude-plugin/plugin.json", PLUGIN_FILE_BODY),
        ("skills/a/SKILL.md", b"archived body"),
    ];
    let m = manifest_of(vec![plugin("acme-plugin", files.clone())], vec![]);
    let b = serve_plugins(&m, &[], "pat-archive-skip");
    setup_runtime().block_on(
        Mock::given(method("GET"))
            .and(path(format!(
                "/v1/bridge/plugins/acme-plugin/archive/{}",
                "0".repeat(64)
            )))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(plugin_archive(&files)))
            .mount(&b.server),
    );

    let first = run_sync(&b.dirs).expect("archive sync succeeds");
    assert_eq!(first.installed, vec!["acme-plugin".to_owned()]);
    assert_eq!(
        fs::read(b.dirs.org_plugins.join("acme-plugin/skills/a/SKILL.md")).unwrap(),
        b"archived body"
    );
    assert_eq!(
        plugin_requests(&b.server),
        1,
        "one archive, no per-file fetches"
    );

    let second = run_sync(&b.dirs).expect("warm sync succeeds");
    assert!(second.installed.is_empty() && second.updated.is_empty());
    assert_eq!(
        plugin_requests(&b.server),
        1,
        "an unchanged plugin is skipped without a request"
    );
    let _ = (&b.server, &b.pat_dir);
}
