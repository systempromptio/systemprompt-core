use systemprompt_bridge::gateway::manifest::{
    AgentEntry, AgentId, AgentName, HookEntry, MANIFEST_INLINE_SCHEMA_VERSION, ManagedMcpServer,
    PluginEntry, PluginFile, SignedManifestBuilder, SkillEntry, UserInfo, ValidatedUrl,
};
use systemprompt_bridge::gateway::manifest_version::ManifestVersion;
use systemprompt_bridge::ids::{McpServerId, PluginId, Sha256Digest, SkillId, SkillName};
use systemprompt_identifiers::{HookId, TenantId, UserId};
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::hooks::{HookCategory, HookEvent};
use systemprompt_test_fixtures::unique_user_id;

const FAKE_SHA: &str = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";

fn version(s: &str) -> ManifestVersion {
    ManifestVersion::try_new(s).expect("valid manifest version literal")
}

fn builder(version_suffix: &str) -> SignedManifestBuilder {
    builder_for(version_suffix, unique_user_id("builder"))
}

fn builder_for(version_suffix: &str, user_id: UserId) -> SignedManifestBuilder {
    SignedManifestBuilder::new(
        version(&format!("2026-04-22T00:00:00Z-{version_suffix}")),
        chrono::DateTime::parse_from_rfc3339("2026-04-22T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        chrono::DateTime::parse_from_rfc3339("2026-04-22T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        user_id,
    )
}

fn sample_plugin() -> PluginEntry {
    PluginEntry {
        id: PluginId::try_new("plugin-1").unwrap(),
        version: "1.0.0".into(),
        sha256: Sha256Digest::try_new(FAKE_SHA).unwrap(),
        files: vec![PluginFile {
            path: "/plugins/p1.json".into(),
            sha256: Sha256Digest::try_new(FAKE_SHA).unwrap(),
            size: 42,
        }],
        hooks: Default::default(),
        publication: None,
    }
}

fn sample_skill() -> SkillEntry {
    SkillEntry {
        publication: None,
        id: SkillId::try_new("s1").unwrap(),
        name: SkillName::try_new("Skill 1").unwrap(),
        description: "desc".into(),
        file_path: "/skills/s1.md".into(),
        tags: vec![],
        sha256: Sha256Digest::try_new(FAKE_SHA).unwrap(),
        instructions: Some("do the thing".into()),
        source: None,
        hosts: Vec::new(),
        plugins: Vec::new(),
        frontmatter: None,
    }
}

fn sample_agent() -> AgentEntry {
    AgentEntry {
        id: AgentId::new("a1"),
        name: AgentName::try_new("agent1").unwrap(),
        display_name: "Agent 1".into(),
        description: "d".into(),
        version: "1.0".into(),
        endpoint: "/api/agent1".into(),
        enabled: true,
        is_default: false,
        is_primary: true,
        provider: Some(systemprompt_identifiers::ProviderId::new("anthropic")),
        model: Some(systemprompt_identifiers::ModelId::new("claude")),
        mcp_servers: Default::default(),
        skills: Default::default(),
        tags: vec![],
        system_prompt: None,
        plugin: None,
        tools: Default::default(),
        eager: Default::default(),
    }
}

fn sample_hook() -> HookEntry {
    HookEntry {
        id: HookId::new("hook-1"),
        name: "hook1".into(),
        description: "a hook".into(),
        version: "1.0.0".into(),
        event: HookEvent::PreToolUse,
        matcher: "*".into(),
        command: "echo hi".into(),
        is_async: false,
        timeout: None,
        category: HookCategory::Custom,
        tags: vec![],
        sha256: Sha256Digest::try_new(FAKE_SHA).unwrap(),
    }
}

fn sample_mcp_server() -> ManagedMcpServer {
    ManagedMcpServer {
        id: systemprompt_identifiers::McpServerId::try_new("github").expect("valid McpServerId"),
        name: McpServerId::try_new("github").unwrap(),
        url: ValidatedUrl::try_new("https://mcp.example.com/github").expect("valid ValidatedUrl"),
        transport: None,
        headers: None,
        oauth: None,
        tool_policy: None,
        toolsets: Vec::new(),
    }
}

fn sample_user(id: UserId) -> UserInfo {
    UserInfo {
        id,
        name: "alice".into(),
        email: "a@e.com".into(),
        display_name: Some("Alice".into()),
        roles: vec!["admin".into()],
    }
}

#[test]
fn minimal_build_has_empty_collections() {
    let manifest = builder("00aaaaaa").build();

    assert!(manifest.plugins.is_empty());
    assert!(manifest.skills.is_empty());
    assert!(manifest.agents.is_empty());
    assert!(manifest.hooks.is_empty());
    assert!(manifest.managed_mcp_servers.is_empty());
    assert!(manifest.revocations.is_empty());
    assert!(manifest.enabled_hosts.is_empty());
    assert!(manifest.tenant_id.is_none());
    assert!(manifest.user.is_none());
}

#[test]
fn minimal_build_preserves_constructor_fields() {
    let user_id = unique_user_id("builder");
    let manifest = builder_for("01aaaaaa", user_id.clone()).build();

    assert_eq!(manifest.issued_at.to_rfc3339(), "2026-04-22T00:00:00+00:00");
    assert_eq!(
        manifest.not_before.to_rfc3339(),
        "2026-04-22T00:00:00+00:00"
    );
    assert_eq!(manifest.user_id, user_id);
    assert_eq!(manifest.min_schema_version, MANIFEST_INLINE_SCHEMA_VERSION);
    assert_eq!(
        manifest.manifest_version.as_str(),
        "2026-04-22T00:00:00Z-01aaaaaa"
    );
}

#[test]
fn with_plugins_populates_field() {
    let manifest = builder("02aaaaaa")
        .with_plugins(vec![sample_plugin()])
        .build();

    assert_eq!(manifest.plugins.len(), 1);
    assert_eq!(manifest.plugins[0].id.as_str(), "plugin-1");
}

#[test]
fn with_skills_populates_field() {
    let manifest = builder("03aaaaaa")
        .with_skills(vec![sample_skill()])
        .build();

    assert_eq!(manifest.skills.len(), 1);
    assert_eq!(manifest.skills[0].id.as_str(), "s1");
}

#[test]
fn with_agents_populates_field() {
    let manifest = builder("04aaaaaa")
        .with_agents(vec![sample_agent()])
        .build();

    assert_eq!(manifest.agents.len(), 1);
    assert_eq!(manifest.agents[0].id.as_str(), "a1");
}

#[test]
fn with_hooks_populates_field() {
    let manifest = builder("05aaaaaa").with_hooks(vec![sample_hook()]).build();

    assert_eq!(manifest.hooks.len(), 1);
    assert_eq!(manifest.hooks[0].id.as_str(), "hook-1");
    assert_eq!(manifest.hooks[0].event, HookEvent::PreToolUse);
}

#[test]
fn with_managed_mcp_servers_populates_field() {
    let manifest = builder("06aaaaaa")
        .with_managed_mcp_servers(vec![sample_mcp_server()])
        .build();

    assert_eq!(manifest.managed_mcp_servers.len(), 1);
    assert_eq!(manifest.managed_mcp_servers[0].name.as_str(), "github");
}

#[test]
fn with_revocations_populates_field() {
    let manifest = builder("07aaaaaa")
        .with_revocations(vec!["rev-1".into(), "rev-2".into()])
        .build();

    assert_eq!(manifest.revocations, vec!["rev-1", "rev-2"]);
}

#[test]
fn with_enabled_hosts_populates_field() {
    let manifest = builder("08aaaaaa")
        .with_enabled_hosts(vec![HostKind::ClaudeDesktop])
        .build();

    assert_eq!(manifest.enabled_hosts, vec![HostKind::ClaudeDesktop.id()]);
}

#[test]
fn with_tenant_id_populates_field() {
    let manifest = builder("09aaaaaa")
        .with_tenant_id(TenantId::new("tenant-abc"))
        .build();

    let tenant = manifest.tenant_id.expect("tenant_id set");
    assert_eq!(tenant.as_str(), "tenant-abc");
}

#[test]
fn with_user_populates_field() {
    let user_id = unique_user_id("builder");
    let manifest = builder("0aaaaaaa")
        .with_user(sample_user(user_id.clone()))
        .build();

    let user = manifest.user.expect("user set");
    assert_eq!(user.name, "alice");
    assert_eq!(user.id, user_id);
}

#[test]
fn all_setters_round_trip_together() {
    let manifest = builder("0baaaaaa")
        .with_plugins(vec![sample_plugin()])
        .with_skills(vec![sample_skill()])
        .with_agents(vec![sample_agent()])
        .with_hooks(vec![sample_hook()])
        .with_managed_mcp_servers(vec![sample_mcp_server()])
        .with_revocations(vec!["rev-1".into()])
        .with_enabled_hosts(vec![HostKind::ClaudeDesktop])
        .with_tenant_id(TenantId::new("tenant-abc"))
        .with_user(sample_user(unique_user_id("builder")))
        .build();

    assert_eq!(manifest.plugins.len(), 1);
    assert_eq!(manifest.skills.len(), 1);
    assert_eq!(manifest.agents.len(), 1);
    assert_eq!(manifest.hooks.len(), 1);
    assert_eq!(manifest.managed_mcp_servers.len(), 1);
    assert_eq!(manifest.revocations.len(), 1);
    assert_eq!(manifest.enabled_hosts.len(), 1);
    assert!(manifest.tenant_id.is_some());
    assert!(manifest.user.is_some());
}
