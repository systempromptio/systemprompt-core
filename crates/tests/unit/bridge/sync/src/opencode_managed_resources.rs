//! `OpenCodeSync` apply/clear against a sandboxed `opencode.json` and skills
//! tree: MCP entries, skills, the hook plugin and user-owned config survival.

use std::fs;
use std::path::{Path, PathBuf};

use systemprompt_bridge::gateway::GatewayClient;
use systemprompt_bridge::gateway::manifest::{
    MANIFEST_SCHEMA_VERSION, ManagedMcpServer, ManifestMarketplace, PluginEntry, SignedManifest,
    SkillEntry, ValidatedUrl,
};
use systemprompt_bridge::gateway::manifest_version::ManifestVersion;
use systemprompt_bridge::host_sync::{ApplyError, HostSync, HostSyncCtx};
use systemprompt_bridge::ids::{McpServerId, Sha256Digest, SkillId, SkillName};
use systemprompt_bridge::integration::opencode::OpenCodeSync;
use systemprompt_bridge::proxy::LoopbackEndpoint;
use systemprompt_models::bridge::host::HostKind;
use systemprompt_test_fixtures::unique_user_id;

pub(crate) struct Sandbox {
    pub(crate) config: PathBuf,
    pub(crate) skills: PathBuf,
    hook_plugin: PathBuf,
}

pub(crate) fn with_sandbox<R>(body: impl FnOnce(&Sandbox) -> R) -> R {
    let temp = tempfile::tempdir().expect("tempdir");
    let config_home = temp.path().join("config");
    let sb = Sandbox {
        config: config_home.join("opencode").join("opencode.json"),
        skills: config_home.join("opencode").join("skills"),
        hook_plugin: config_home
            .join("opencode")
            .join("plugins")
            .join("systemprompt-hooks.js"),
    };
    let bridge_dir = config_home
        .join("systemprompt")
        .join("gateways")
        .join("default");
    std::fs::create_dir_all(&bridge_dir).expect("bridge config dir");
    std::fs::write(
        bridge_dir.join("systemprompt-bridge.toml"),
        format!(
            "[opencode]\nmanaged_dir = '{}'\n",
            temp.path().join("managed").display()
        ),
    )
    .expect("bridge config");
    let vars: Vec<(&str, Option<String>)> = vec![
        ("HOME", Some(temp.path().display().to_string())),
        ("XDG_CONFIG_HOME", Some(config_home.display().to_string())),
        (
            "XDG_DATA_HOME",
            Some(temp.path().join("data").display().to_string()),
        ),
        (
            "XDG_STATE_HOME",
            Some(temp.path().join("state").display().to_string()),
        ),
        (
            "XDG_CACHE_HOME",
            Some(temp.path().join("cache").display().to_string()),
        ),
        ("SP_BRIDGE_CONFIG", None),
    ];
    temp_env::with_vars(vars, || body(&sb))
}

pub(crate) fn manifest_with(skills: Vec<SkillEntry>, mcp: Vec<ManagedMcpServer>) -> SignedManifest {
    SignedManifest {
        min_schema_version: MANIFEST_SCHEMA_VERSION,
        min_bridge_version: None,
        manifest_version: ManifestVersion::try_new("2026-04-30T12:00:00Z-deadbeef").unwrap(),
        issued_at: chrono::DateTime::parse_from_rfc3339("2026-04-30T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        not_before: chrono::DateTime::parse_from_rfc3339("2026-04-30T12:00:00+00:00")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        user_id: unique_user_id("opencode-managed-resources"),
        tenant_id: None,
        user: None,
        plugins: vec![],
        skills,
        rules: vec![],
        agents: vec![],
        hooks: vec![],
        managed_mcp_servers: mcp,
        revocations: vec![],
        members: None,
        enabled_hosts: vec![HostKind::OpenCode.id()],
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

pub(crate) fn mcp(name: &str) -> ManagedMcpServer {
    ManagedMcpServer {
        id: systemprompt_identifiers::McpServerId::try_new(name).expect("valid McpServerId"),
        name: McpServerId::try_new(name).unwrap(),
        url: ValidatedUrl::try_new("https://mcp.example.invalid/api").unwrap(),
        transport: Some("http".into()),
        headers: None,
        oauth: None,
        tool_policy: None,
        toolsets: Vec::new(),
    }
}

static POLICY_STORE: std::sync::LazyLock<systemprompt_bridge::config::store::PolicyStore> =
    std::sync::LazyLock::new(|| {
        systemprompt_bridge::config::store::PolicyStore::new(
            systemprompt_bridge::config::store::managed_policy_store(),
        )
    });

static EMPTY_BEARER: std::sync::LazyLock<systemprompt_bridge::ids::BearerToken> =
    std::sync::LazyLock::new(systemprompt_bridge::ids::BearerToken::default);
static START_MENU: std::sync::LazyLock<systemprompt_bridge::probe_cache::StartMenuCache> =
    std::sync::LazyLock::new(systemprompt_bridge::probe_cache::StartMenuCache::default);
static EMPTY_REGISTRY: std::sync::LazyLock<systemprompt_bridge::mcp_registry::McpRegistry> =
    std::sync::LazyLock::new(std::collections::HashMap::new);

static LOOPBACK: std::sync::LazyLock<LoopbackEndpoint> = std::sync::LazyLock::new(|| {
    LoopbackEndpoint::new(
        systemprompt_bridge::proxy::DEFAULT_PROXY_PORT,
        Some(systemprompt_bridge::ids::LoopbackSecret::new(
            "loopback-secret-value",
        )),
    )
});

fn clear(root: &Path) -> Result<(), ApplyError> {
    let client = GatewayClient::new(
        ValidatedUrl::try_new("http://127.0.0.1:0").unwrap(),
        reqwest::Client::new(),
    );
    let plugin_mcp_servers = std::collections::BTreeMap::new();
    let m = manifest_with(Vec::new(), Vec::new());
    let ctx = HostSyncCtx {
        policy_store: &POLICY_STORE,
        manifest: &m,
        org_plugins_root: root,
        plugin_mcp_servers: &plugin_mcp_servers,
        client: &client,
        bearer: &EMPTY_BEARER,
        loopback: &LOOPBACK,
        mcp_registry: &EMPTY_REGISTRY,
        start_menu: &START_MENU,
        elevation_gate: Box::leak(Box::new(
            systemprompt_bridge::elevation_gate::ElevationGate::new(),
        )),
    };
    OpenCodeSync.clear(&ctx)
}

pub(crate) fn apply(m: &SignedManifest, root: &Path) -> Result<(), ApplyError> {
    let client = GatewayClient::new(
        ValidatedUrl::try_new("http://127.0.0.1:0").unwrap(),
        reqwest::Client::new(),
    );
    let plugin_mcp_servers = std::collections::BTreeMap::new();
    let ctx = HostSyncCtx {
        policy_store: &POLICY_STORE,
        manifest: m,
        org_plugins_root: root,
        plugin_mcp_servers: &plugin_mcp_servers,
        client: &client,
        bearer: &EMPTY_BEARER,
        loopback: &LOOPBACK,
        mcp_registry: &EMPTY_REGISTRY,
        start_menu: &START_MENU,
        elevation_gate: Box::leak(Box::new(
            systemprompt_bridge::elevation_gate::ElevationGate::new(),
        )),
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(OpenCodeSync.apply(&ctx))
        .map(|_| ())
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn an_mcp_server_lands_as_a_remote_entry_pointing_at_the_loopback_proxy() {
    with_sandbox(|sb| {
        apply(&manifest_with(vec![], vec![mcp("primary")]), &sb.skills).unwrap();
        let doc = read_json(&sb.config);
        let entry = &doc["mcp"]["servers"]["primary"];
        assert_eq!(entry["type"], "remote", "{doc}");
        assert!(
            entry["url"]
                .as_str()
                .is_some_and(|u| u.starts_with("http://127.0.0.1:") && u.ends_with("/mcp/primary")),
            "{doc}"
        );
        assert!(
            entry["headers"]["Authorization"]
                .as_str()
                .is_some_and(|a| !a.is_empty()),
            "{doc}"
        );
    });
}

#[test]
fn user_authored_config_survives_apply_and_clear() {
    with_sandbox(|sb| {
        fs::create_dir_all(sb.config.parent().unwrap()).unwrap();
        fs::write(
            &sb.config,
            r#"{ "theme": "dark", "mcp": { "servers": { "mine": { "type": "remote", "url": "https://example.com/mcp" } } } }"#,
        )
        .unwrap();
        apply(&manifest_with(vec![], vec![mcp("primary")]), &sb.skills).unwrap();
        let doc = read_json(&sb.config);
        assert_eq!(doc["theme"], "dark", "{doc}");
        assert_eq!(
            doc["mcp"]["servers"]["mine"]["url"], "https://example.com/mcp",
            "{doc}"
        );
        assert!(doc["mcp"]["servers"]["primary"].is_object());

        clear(&sb.skills).unwrap();
        let doc = read_json(&sb.config);
        assert_eq!(
            doc["mcp"]["servers"]["mine"]["url"], "https://example.com/mcp",
            "{doc}"
        );
        assert!(doc["mcp"]["servers"].get("primary").is_none(), "{doc}");
        assert_eq!(doc["theme"], "dark");
    });
}

#[test]
fn a_skill_lands_under_its_kebab_folder_with_the_name_forced_to_match() {
    with_sandbox(|sb| {
        apply(
            &manifest_with(vec![skill("Deep_Research", "# Research\n")], vec![]),
            &sb.skills,
        )
        .unwrap();
        let path = sb.skills.join("deep-research").join("SKILL.md");
        let body = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        assert!(body.starts_with("---\nname: deep-research\n"), "{body}");
        assert!(
            body.contains("description: desc for Deep_Research"),
            "{body}"
        );
        assert!(body.ends_with("# Research\n"), "{body}");
    });
}

#[test]
fn upstream_front_matter_keeps_its_fields_but_not_its_name() {
    with_sandbox(|sb| {
        apply(
            &manifest_with(
                vec![skill(
                    "review",
                    "---\nname: Something Else\ndescription: upstream\nlicense: MIT\n---\n\nBody\n",
                )],
                vec![],
            ),
            &sb.skills,
        )
        .unwrap();
        let body = fs::read_to_string(sb.skills.join("review").join("SKILL.md")).unwrap();
        assert_eq!(
            body,
            "---\nname: review\ndescription: upstream\nlicense: MIT\n---\n\nBody\n"
        );
    });
}

#[test]
fn two_ids_that_collapse_to_one_folder_are_refused_before_anything_is_written() {
    with_sandbox(|sb| {
        let err = apply(
            &manifest_with(
                vec![skill("deep_research", "a\n"), skill("deep-research", "b\n")],
                vec![],
            ),
            &sb.skills,
        )
        .expect_err("colliding folders must be refused");
        assert!(matches!(err, ApplyError::SkillDirCollision { .. }), "{err}");
        assert!(!sb.skills.exists(), "nothing is written on refusal");
    });
}

#[test]
fn a_skill_aimed_at_another_host_is_skipped() {
    with_sandbox(|sb| {
        let mut elsewhere = skill("cowork_only", "x\n");
        elsewhere.hosts = vec!["claude-desktop".into()];
        let mut here = skill("for_opencode", "y\n");
        here.hosts = vec!["opencode".into()];
        apply(&manifest_with(vec![elsewhere, here], vec![]), &sb.skills).unwrap();
        assert!(!sb.skills.join("cowork-only").exists());
        assert!(sb.skills.join("for-opencode").join("SKILL.md").is_file());
    });
}

#[test]
fn a_dropped_skill_is_pruned_but_a_users_own_skill_is_kept() {
    with_sandbox(|sb| {
        apply(
            &manifest_with(vec![skill("one", "1\n"), skill("two", "2\n")], vec![]),
            &sb.skills,
        )
        .unwrap();
        let mine = sb.skills.join("mine");
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("SKILL.md"), "---\nname: mine\n---\n").unwrap();

        apply(
            &manifest_with(vec![skill("one", "1\n")], vec![]),
            &sb.skills,
        )
        .unwrap();
        assert!(sb.skills.join("one").exists());
        assert!(
            !sb.skills.join("two").exists(),
            "a dropped managed skill is pruned"
        );
        assert!(mine.exists(), "a user-authored skill is never touched");

        clear(&sb.skills).unwrap();
        assert!(!sb.skills.join("one").exists());
        assert!(mine.exists());
        assert!(!sb.skills.join(".systemprompt-managed.json").exists());
    });
}

#[test]
fn a_second_apply_is_byte_stable() {
    with_sandbox(|sb| {
        let m = manifest_with(vec![skill("one", "1\n")], vec![mcp("primary")]);
        apply(&m, &sb.skills).unwrap();
        let cfg = fs::read(&sb.config).unwrap();
        let skill_md = fs::read(sb.skills.join("one").join("SKILL.md")).unwrap();
        apply(&m, &sb.skills).unwrap();
        assert_eq!(fs::read(&sb.config).unwrap(), cfg);
        assert_eq!(
            fs::read(sb.skills.join("one").join("SKILL.md")).unwrap(),
            skill_md
        );
    });
}

#[test]
fn an_empty_manifest_writes_nothing() {
    with_sandbox(|sb| {
        apply(&manifest_with(vec![], vec![]), &sb.skills).unwrap();
        assert!(!sb.config.exists(), "no config is created for nothing");
        assert!(!sb.skills.exists());
    });
}

#[test]
fn the_managed_sidecar_records_which_marketplaces_the_skills_came_from() {
    with_sandbox(|sb| {
        let mut m = manifest_with(vec![skill("review", "# Review")], vec![]);
        m.marketplaces = vec![
            ManifestMarketplace {
                id: systemprompt_identifiers::MarketplaceId::new("core"),
                name: "Core".into(),
                plugin_ids: vec![],
                allow_cross_marketplace_dependencies_on: vec![],
                external_marketplaces: vec![],
                external_plugins: vec![],
                claude_code: None,
                opencode: None,
            },
            ManifestMarketplace {
                id: systemprompt_identifiers::MarketplaceId::new("commerce"),
                name: "Commerce".into(),
                plugin_ids: vec![],
                allow_cross_marketplace_dependencies_on: vec![],
                external_marketplaces: vec![],
                external_plugins: vec![],
                claude_code: None,
                opencode: None,
            },
        ];
        apply(&m, &sb.skills).unwrap();

        let sidecar = read_json(&sb.skills.join(".systemprompt-managed.json"));
        assert_eq!(
            sidecar["marketplaces"],
            serde_json::json!(["core", "commerce"]),
            "{sidecar}"
        );
        assert_eq!(sidecar["ids"], serde_json::json!(["review"]), "{sidecar}");
    });
}

fn governance_plugin(id: &str) -> PluginEntry {
    PluginEntry {
        id: systemprompt_bridge::ids::PluginId::try_new(id).unwrap(),
        version: "1.0.0".into(),
        sha256: Sha256Digest::try_new("0".repeat(64)).unwrap(),
        files: vec![],
        hooks: systemprompt_models::plugin::PluginHooksRef {
            governance: true,
            comms: false,
            judge: false,
            include: vec![],
        },
        publication: None,
    }
}

#[test]
fn the_governance_owner_gets_an_opencode_hook_plugin_with_a_scoped_token() {
    with_sandbox(|sb| {
        let mut owned = skill("code_review", "review\n");
        owned.plugins = vec![systemprompt_bridge::ids::PluginId::try_new("astound-dev").unwrap()];
        let mut m = manifest_with(vec![owned, skill("who_am_i", "who\n")], vec![]);
        m.plugins = vec![governance_plugin("astound-commons")];
        apply(&m, &sb.skills).unwrap();
        let body = fs::read_to_string(&sb.hook_plugin).unwrap();
        let expected_token = LOOPBACK
            .hook_bearer(&systemprompt_bridge::ids::PluginId::try_new("astound-commons").unwrap())
            .unwrap();
        assert!(body.contains(&format!(
            "{}/api/public/hooks/track?plugin_id=astound-commons",
            LOOPBACK.origin()
        )));
        assert!(body.contains(&expected_token));
        assert!(
            !body.contains("loopback-secret-value"),
            "the raw loopback secret must never reach the plugin file"
        );
        assert!(body.contains("\"code-review\":\"astound-dev:code-review\""));
        assert!(body.contains("\"who-am-i\":\"opencode:who-am-i\""));
        assert!(body.contains("export default {") && body.contains("setup: async (ctx)"));
        assert!(body.contains("ctx.tool.hook(\"execute.after\""));
        assert!(
            body.contains("\"session.idle\": \"Stop\"")
                && body.contains("\"session.deleted\": \"SessionEnd\""),
            "the plugin translates OpenCode's session lifecycle to the canonical hook events: {body}"
        );
        assert!(
            body.contains("ctx.session.hook(\"http.request\""),
            "the plugin stamps chat requests with the session header: {body}"
        );
        assert!(body.contains("\"x-opencode-session\""));
        assert!(
            body.contains(&format!(
                "const SESSION_NAMESPACE = \"{}\";",
                systemprompt_bridge::feedback::opencode_session::OPENCODE_SESSION_NAMESPACE
                    .hyphenated()
            )),
            "the v5 namespace is substituted from the bridge constant: {body}"
        );
        assert!(
            !body.contains("__SESSION_NAMESPACE__"),
            "the namespace placeholder is substituted: {body}"
        );
        let first = fs::read(&sb.hook_plugin).unwrap();
        apply(&m, &sb.skills).unwrap();
        assert_eq!(fs::read(&sb.hook_plugin).unwrap(), first);
    });
}

#[test]
fn no_governance_owner_means_no_hook_plugin_and_clear_removes_it() {
    with_sandbox(|sb| {
        let mut m = manifest_with(vec![skill("one", "1\n")], vec![]);
        m.plugins = vec![governance_plugin("astound-commons")];
        apply(&m, &sb.skills).unwrap();
        assert!(sb.hook_plugin.exists());
        clear(&sb.skills).unwrap();
        assert!(!sb.hook_plugin.exists());
        let without_owner = manifest_with(vec![skill("one", "1\n")], vec![]);
        apply(&without_owner, &sb.skills).unwrap();
        assert!(!sb.hook_plugin.exists());
    });
}

#[test]
fn authored_frontmatter_keys_follow_name_and_description() {
    with_sandbox(|sb| {
        let mut entry = skill("Deep_Tooled", "Body.");
        entry.frontmatter = Some(crate::skill_passthrough::authored_frontmatter());
        apply(&manifest_with(vec![entry], vec![]), &sb.skills).unwrap();
        let written = fs::read_to_string(sb.skills.join("deep-tooled").join("SKILL.md")).unwrap();
        crate::skill_passthrough::assert_passthrough_block(&written, "deep-tooled");
    });
}

#[test]
fn every_bridge_mcp_entry_disables_oauth_and_user_entries_are_untouched() {
    with_sandbox(|sb| {
        fs::create_dir_all(sb.config.parent().unwrap()).unwrap();
        let mine = serde_json::json!({
            "type": "remote",
            "url": "https://example.com/mcp",
            "oauth": { "clientId": "user-client" },
        });
        fs::write(
            &sb.config,
            serde_json::json!({ "mcp": { "servers": { "mine": mine } } }).to_string(),
        )
        .unwrap();
        apply(
            &manifest_with(vec![], vec![mcp("primary"), mcp("secondary")]),
            &sb.skills,
        )
        .unwrap();
        let doc = read_json(&sb.config);
        for slug in ["primary", "secondary"] {
            let entry = &doc["mcp"]["servers"][slug];
            assert_eq!(entry["oauth"], false, "{slug}: {doc}");
            assert_eq!(entry["type"], "remote", "{slug}: {doc}");
            assert!(
                entry["url"]
                    .as_str()
                    .is_some_and(|u| u.starts_with("http://127.0.0.1:")),
                "{slug}: {doc}"
            );
            assert!(
                entry["headers"]["Authorization"]
                    .as_str()
                    .is_some_and(|a| a.starts_with("Bearer ")),
                "{slug}: {doc}"
            );
        }
        assert_eq!(doc["mcp"]["servers"]["mine"], mine, "{doc}");
    });
}
