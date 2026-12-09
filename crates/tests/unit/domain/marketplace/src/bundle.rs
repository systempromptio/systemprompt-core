use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use systemprompt_identifiers::{
    AgentId, AgentName, LibraryArtifactId, MarketplaceRuleId, McpServerId, PluginId, RuleName,
    SkillId, SkillName, ValidatedUrl,
};
use systemprompt_manifest::services::{PluginAuthor, PluginConfig, PluginScript, ServicesConfig};
use systemprompt_marketplace::MarketplaceCache;
use systemprompt_marketplace::bundle::{
    BundleContent, PluginBundle, build_plugin_bundle, bundle_has_content,
};
use systemprompt_marketplace::catalog::{load_plugins, plugin_bundles};
use systemprompt_models::bridge::ids::Sha256Digest;
use systemprompt_models::bridge::manifest::{
    AgentEntry, ArtifactEntry, ManagedMcpServer, RuleEntry, SkillEntry,
};
use systemprompt_models::bridge::plugin_bundle::{
    PLUGIN_MANIFEST_RELPATH, PluginManifest, bundle_has_manifest,
};
use systemprompt_models::plugin::{ComponentSource, PluginComponentRef};

use crate::helpers::{config_with, include, marketplace};

static NO_DISABLED: BTreeSet<String> = BTreeSet::new();

fn zero_digest() -> Sha256Digest {
    Sha256Digest::try_new("0".repeat(64)).expect("zero digest is valid hex")
}

fn skill_entry(id: &str, description: &str, instructions: &str) -> SkillEntry {
    SkillEntry {
        publication: None,
        id: SkillId::try_new(id).expect("skill id"),
        name: SkillName::try_new(id.replace('_', " ")).expect("skill name"),
        description: description.to_owned(),
        file_path: format!("/nonexistent/skills/{id}/SKILL.md"),
        tags: vec![],
        sha256: zero_digest(),
        instructions: Some(instructions.to_owned()),
        source: None,
        hosts: Vec::new(),
        plugins: Vec::new(),
        frontmatter: None,
    }
}

fn skill_entry_at(id: &str, description: &str, instructions: &str, file_path: &str) -> SkillEntry {
    let mut e = skill_entry(id, description, instructions);
    e.file_path = file_path.to_owned();
    e
}

fn mcp_server(name: &str, url: &str) -> ManagedMcpServer {
    ManagedMcpServer {
        id: systemprompt_identifiers::McpServerId::try_new(name).expect("valid McpServerId"),
        name: McpServerId::try_new(name).expect("mcp name"),
        url: ValidatedUrl::try_new(url).expect("mcp url"),
        transport: Some("http".to_owned()),
        headers: None,
        oauth: None,
        tool_policy: None,
        toolsets: Vec::new(),
    }
}

fn agent_entry(id: &str, description: &str, prompt: Option<&str>) -> AgentEntry {
    AgentEntry {
        id: AgentId::new(id),
        name: AgentName::try_new(id).expect("agent name"),
        display_name: id.to_owned(),
        description: description.to_owned(),
        version: "1.0.0".to_owned(),
        endpoint: String::new(),
        enabled: true,
        is_default: false,
        is_primary: false,
        provider: None,
        model: None,
        mcp_servers: PluginComponentRef::default(),
        skills: PluginComponentRef::default(),
        tags: vec![],
        system_prompt: prompt.map(str::to_owned),
        plugin: None,
        tools: Default::default(),
        eager: Default::default(),
    }
}

pub(crate) fn explicit(ids: &[&str]) -> PluginComponentRef {
    PluginComponentRef {
        source: ComponentSource::Explicit,
        include: ids.iter().map(|s| (*s).to_owned()).collect(),
        ..Default::default()
    }
}

pub(crate) fn plugin_config(
    id: &str,
    skills: PluginComponentRef,
    agents: PluginComponentRef,
) -> PluginConfig {
    PluginConfig {
        id: PluginId::new(id),
        name: format!("{id} plugin"),
        description: format!("{id} description"),
        version: "1.0.0".to_owned(),
        enabled: true,
        rules: PluginComponentRef::default(),
        author: PluginAuthor {
            name: "test".to_owned(),
            email: "test@example.com".to_owned(),
        },
        keywords: vec![],
        license: "BSL-1.0".to_owned(),
        category: "demo".to_owned(),
        skills,
        agents,
        mcp_servers: PluginComponentRef::default(),
        content_sources: PluginComponentRef::default(),
        artifacts: PluginComponentRef::default(),
        hooks: Default::default(),
        scripts: vec![],
        dependencies: vec![],
    }
}

#[test]
fn build_plugin_bundle_generates_manifest_and_layout() {
    let skills = vec![skill_entry("use_dangerous_secret", "danger", "do not leak")];
    let agents = vec![agent_entry(
        "developer_agent",
        "the dev",
        Some("You are dev"),
    )];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config(
        "demo-plugin",
        explicit(&["use_dangerous_secret"]),
        explicit(&["developer_agent"]),
    );

    let bundle = build_plugin_bundle(&config, &content).expect("build bundle");

    assert!(bundle_has_manifest(bundle.keys().map(String::as_str)));
    assert!(bundle_has_content(&bundle));
    assert!(bundle.contains_key("skills/use-dangerous-secret/SKILL.md"));
    assert!(bundle.contains_key("agents/developer_agent.md"));

    let manifest: PluginManifest =
        serde_json::from_slice(&bundle[PLUGIN_MANIFEST_RELPATH].bytes).expect("parse manifest");
    assert_eq!(manifest.name, "demo-plugin");
    assert_eq!(manifest.description, "demo-plugin description");
    assert!(
        manifest.version.starts_with("1.0.0+"),
        "version should carry a content hash: {}",
        manifest.version
    );
}

#[test]
fn build_plugin_bundle_instance_source_includes_all_minus_exclude() {
    let skills = vec![
        skill_entry("a_skill", "a", "ab"),
        skill_entry("b_skill", "b", "bb"),
    ];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut config = plugin_config(
        "p",
        PluginComponentRef::default(),
        PluginComponentRef::default(),
    );
    config.skills.source = ComponentSource::Instance;
    config.skills.exclude = vec!["b_skill".to_owned()];

    let bundle = build_plugin_bundle(&config, &content).expect("build bundle");
    assert!(bundle.contains_key("skills/a-skill/SKILL.md"));
    assert!(!bundle.contains_key("skills/b-skill/SKILL.md"));
}

#[test]
fn build_plugin_bundle_is_deterministic() {
    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config("p", explicit(&["s"]), PluginComponentRef::default());

    let first = build_plugin_bundle(&config, &content).expect("build");
    let second = build_plugin_bundle(&config, &content).expect("build");
    let first_json = &first[PLUGIN_MANIFEST_RELPATH].bytes;
    let second_json = &second[PLUGIN_MANIFEST_RELPATH].bytes;
    assert_eq!(first_json, second_json);
}

#[test]
fn load_plugins_builds_entry_from_spec_without_prebuilt_dir() {
    let skills = vec![skill_entry("use_dangerous_secret", "d", "x")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut services = ServicesConfig::default();
    services.plugins.insert(
        "demo".to_owned(),
        plugin_config(
            "demo-plugin",
            explicit(&["use_dangerous_secret"]),
            PluginComponentRef::default(),
        ),
    );

    let entries =
        load_plugins(&services, &content, &MarketplaceCache::default()).expect("load plugins");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].id.as_str(), "demo-plugin");
    assert!(!entries[0].files.is_empty());
    assert!(
        entries[0]
            .files
            .iter()
            .any(|f| f.path == PLUGIN_MANIFEST_RELPATH)
    );
}

#[test]
fn load_plugins_skips_spec_with_no_resolvable_content() {
    let content = BundleContent {
        skills: &[],
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut services = ServicesConfig::default();
    services.plugins.insert(
        "demo".to_owned(),
        plugin_config(
            "demo-plugin",
            explicit(&["missing_skill"]),
            PluginComponentRef::default(),
        ),
    );

    let entries =
        load_plugins(&services, &content, &MarketplaceCache::default()).expect("load plugins");
    assert!(
        entries.is_empty(),
        "a spec resolving to no content must be skipped, not shipped as a shell"
    );
}

#[test]
fn bundle_has_manifest_detects_contract_path() {
    assert!(bundle_has_manifest([
        PLUGIN_MANIFEST_RELPATH,
        "skills/x/SKILL.md"
    ]));
    assert!(!bundle_has_manifest(["skills/x/SKILL.md", "agents/y.md"]));
}

#[test]
fn plugin_bundles_skips_content_less_plugin() {
    let content = BundleContent {
        skills: &[],
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut services = ServicesConfig::default();
    services.plugins.insert(
        "demo".to_owned(),
        plugin_config(
            "demo-plugin",
            explicit(&["missing_skill"]),
            PluginComponentRef::default(),
        ),
    );

    let bundles = plugin_bundles(&services, &content).expect("plugin bundles");
    assert!(
        bundles.is_empty(),
        "a content-less plugin must be absent from the served map, mirroring the manifest skip"
    );
}

#[test]
fn plugin_bundles_scopes_to_the_marketplace_include_list() {
    let skills = vec![
        skill_entry("a_skill", "a", "ab"),
        skill_entry("b_skill", "b", "bb"),
    ];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut mp = marketplace("only-a");
    mp.plugins = include(&["plugin-a"]);
    let mut services = config_with(vec![mp]);
    services.plugins.insert(
        "a".to_owned(),
        plugin_config(
            "plugin-a",
            explicit(&["a_skill"]),
            PluginComponentRef::default(),
        ),
    );
    services.plugins.insert(
        "b".to_owned(),
        plugin_config(
            "plugin-b",
            explicit(&["b_skill"]),
            PluginComponentRef::default(),
        ),
    );

    let bundles = plugin_bundles(&services, &content).expect("plugin bundles");
    let ids: Vec<&str> = bundles
        .keys()
        .map(systemprompt_identifiers::PluginId::as_str)
        .collect();
    assert_eq!(
        ids,
        vec!["plugin-a"],
        "a plugin no enabled marketplace includes must be absent from the served map"
    );
}

#[test]
fn plugin_bundles_unions_enabled_marketplaces() {
    let skills = vec![
        skill_entry("a_skill", "a", "ab"),
        skill_entry("b_skill", "b", "bb"),
        skill_entry("c_skill", "c", "cb"),
    ];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut alpha = marketplace("alpha");
    alpha.plugins = include(&["plugin-a"]);
    let mut beta = marketplace("beta");
    beta.plugins = include(&["plugin-b"]);
    let mut services = config_with(vec![alpha, beta]);
    for (key, id, skill) in [
        ("a", "plugin-a", "a_skill"),
        ("b", "plugin-b", "b_skill"),
        ("c", "plugin-c", "c_skill"),
    ] {
        services.plugins.insert(
            key.to_owned(),
            plugin_config(id, explicit(&[skill]), PluginComponentRef::default()),
        );
    }

    let bundles = plugin_bundles(&services, &content).expect("plugin bundles");
    let ids: Vec<&str> = bundles
        .keys()
        .map(systemprompt_identifiers::PluginId::as_str)
        .collect();
    assert_eq!(
        ids,
        vec!["plugin-a", "plugin-b"],
        "the union of both include lists ships; a plugin in neither does not"
    );
}

#[test]
fn manifest_entries_hash_the_served_bytes() {
    use sha2::{Digest, Sha256};

    let skills = vec![skill_entry("use_dangerous_secret", "danger", "do not leak")];
    let agents = vec![agent_entry(
        "developer_agent",
        "the dev",
        Some("You are dev"),
    )];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut services = ServicesConfig::default();
    services.plugins.insert(
        "demo".to_owned(),
        plugin_config(
            "demo-plugin",
            explicit(&["use_dangerous_secret"]),
            explicit(&["developer_agent"]),
        ),
    );

    let entries =
        load_plugins(&services, &content, &MarketplaceCache::default()).expect("load plugins");
    let bundles = plugin_bundles(&services, &content).expect("plugin bundles");
    assert_eq!(entries.len(), 1);

    for entry in &entries {
        let bundle = bundles
            .iter()
            .find(|(id, _)| id.as_str() == entry.id.as_str())
            .map(|(_, bundle)| bundle)
            .expect("the manifest entry has a served bundle");
        assert_eq!(
            entry.files.len(),
            bundle.len(),
            "every served file is recorded in the manifest entry"
        );
        for file in &entry.files {
            let served = bundle.get(&file.path).expect("the manifest path is served");
            let digest: String = Sha256::digest(&served.bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(
                file.sha256.as_str(),
                digest,
                "manifest hash matches served bytes for {}",
                file.path
            );
            assert_eq!(file.size, served.bytes.len() as u64);
        }
    }
}

#[test]
fn cached_bundles_match_the_uncached_build_and_track_input_changes() {
    let skills = vec![skill_entry("cache_skill", "cache", "stay cached")];
    let agents = vec![agent_entry("cache_agent", "cacher", Some("You cache"))];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut services = ServicesConfig::default();
    services.plugins.insert(
        "cache".to_owned(),
        plugin_config(
            "cache-plugin",
            explicit(&["cache_skill"]),
            explicit(&["cache_agent"]),
        ),
    );

    let uncached = comparable(&plugin_bundles(&services, &content).expect("uncached bundles"));
    let cache = MarketplaceCache::default();
    let first = comparable(
        cache
            .bundles(&services, &content)
            .expect("first cached")
            .as_ref(),
    );
    let second = comparable(
        cache
            .bundles(&services, &content)
            .expect("second cached")
            .as_ref(),
    );
    assert_eq!(
        first, uncached,
        "the cached map must be exactly what plugin_bundles produces"
    );
    assert_eq!(
        first, second,
        "an unchanged fingerprint must yield an identical map"
    );

    services.plugins.insert(
        "extra".to_owned(),
        plugin_config("extra-plugin", explicit(&[]), explicit(&["cache_agent"])),
    );
    let rebuilt = comparable(
        cache
            .bundles(&services, &content)
            .expect("rebuilt cached")
            .as_ref(),
    );
    assert_eq!(
        rebuilt,
        comparable(&plugin_bundles(&services, &content).expect("uncached rebuilt")),
        "a changed services config must invalidate the cache and rebuild"
    );
}

fn comparable(
    bundles: &std::collections::BTreeMap<
        systemprompt_identifiers::PluginId,
        std::collections::BTreeMap<String, systemprompt_marketplace::bundle::BundleFile>,
    >,
) -> std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<u8>>> {
    bundles
        .iter()
        .map(|(id, files)| {
            let files = files
                .iter()
                .map(|(path, file)| (path.clone(), file.bytes.clone()))
                .collect();
            (id.as_str().to_owned(), files)
        })
        .collect()
}

#[test]
fn skill_md_emits_owned_keys_then_sorted_frontmatter_and_escapes_quotes() {
    let mut skill = skill_entry("quote_skill", "a \"quoted\" desc", "  trim me  ");
    let mut frontmatter = serde_yaml::Mapping::new();
    frontmatter.insert("disable-model-invocation".into(), true.into());
    frontmatter.insert("title".into(), "Platform owned, never emitted".into());
    frontmatter.insert(
        "allowed-tools".into(),
        serde_yaml::Value::Sequence(vec!["Read".into(), "Bash(git *)".into()]),
    );
    skill.frontmatter = Some(frontmatter);
    let skills = vec![skill];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config(
        "p",
        explicit(&["quote_skill"]),
        PluginComponentRef::default(),
    );

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let md = String::from_utf8(bundle["skills/quote-skill/SKILL.md"].bytes.clone())
        .expect("utf8 SKILL.md");
    assert_eq!(
        md,
        "---\nname: quote-skill\ndescription: \"a \\\"quoted\\\" desc\"\n\
         allowed-tools:\n- Read\n- Bash(git *)\ndisable-model-invocation: true\n---\n\ntrim me\n",
        "SKILL.md carries name and description, then the authored keys sorted, never an owned key",
    );
}

#[test]
fn agent_referenced_skills_are_pulled_into_bundle() {
    let skills = vec![
        skill_entry("base_skill", "b", "body"),
        skill_entry("agent_skill", "a", "agent body"),
    ];
    let mut agent = agent_entry("dev", "dev agent", None);
    agent.skills = explicit(&["agent_skill"]);
    let agents = vec![agent];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config("p", explicit(&["base_skill"]), explicit(&["dev"]));

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    assert!(
        bundle.contains_key("skills/base-skill/SKILL.md"),
        "explicitly-included skill present",
    );
    assert!(
        bundle.contains_key("skills/agent-skill/SKILL.md"),
        "skill referenced via a selected agent is pulled in",
    );
}

#[test]
fn invalid_explicit_skill_id_is_ignored() {
    let skills = vec![skill_entry("good_skill", "g", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config(
        "p",
        explicit(&["good_skill", ""]),
        PluginComponentRef::default(),
    );

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    assert!(bundle.contains_key("skills/good-skill/SKILL.md"));
    assert!(
        bundle_has_content(&bundle),
        "an invalid id is skipped without aborting the bundle",
    );
}

#[test]
fn aux_files_are_collected_and_executable_bit_set() {
    let dir = tempfile::tempdir().expect("temp dir");
    let skill_dir = dir.path().join("skills").join("aux-skill");
    let scripts_dir = skill_dir.join("scripts");
    let nested = scripts_dir.join("nested");
    std::fs::create_dir_all(&nested).expect("create dirs");
    std::fs::write(scripts_dir.join("run.sh"), b"#!/bin/sh\necho hi\n").expect("write sh");
    std::fs::write(scripts_dir.join("notes.txt"), b"plain text").expect("write txt");
    std::fs::write(scripts_dir.join("logo.png"), b"\x89PNG binary").expect("write png");
    std::fs::write(scripts_dir.join(".hidden"), b"skip me").expect("write hidden");
    std::fs::write(nested.join("deep.py"), b"print('hi')\n").expect("write py");
    let pycache = scripts_dir.join("__pycache__");
    std::fs::create_dir_all(&pycache).expect("create pycache");
    std::fs::write(pycache.join("x.txt"), b"ignored").expect("write pycache");

    let skill_md_path = skill_dir.join("SKILL.md");
    std::fs::write(&skill_md_path, b"body").expect("write skill md");

    let skills = vec![skill_entry_at(
        "aux_skill",
        "aux",
        "body",
        &skill_md_path.to_string_lossy(),
    )];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config("p", explicit(&["aux_skill"]), PluginComponentRef::default());

    let bundle = build_plugin_bundle(&config, &content).expect("build");

    let sh = bundle
        .get("skills/aux-skill/scripts/run.sh")
        .expect("shell script collected");
    assert!(sh.executable, "sh files are executable");
    assert_eq!(sh.bytes, b"#!/bin/sh\necho hi\n");

    let txt = bundle
        .get("skills/aux-skill/scripts/notes.txt")
        .expect("text file collected");
    assert!(!txt.executable, "txt files are not executable");

    let py = bundle
        .get("skills/aux-skill/scripts/nested/deep.py")
        .expect("nested python collected with relative path");
    assert!(py.executable, "py files are executable");

    assert!(
        !bundle.contains_key("skills/aux-skill/scripts/logo.png"),
        "binary extensions are excluded",
    );
    assert!(
        !bundle.contains_key("skills/aux-skill/scripts/.hidden"),
        "dotfiles are excluded",
    );
    assert!(
        !bundle.keys().any(|k| k.contains("__pycache__")),
        "__pycache__ is skipped",
    );
}

#[test]
fn mcp_file_assembles_referenced_servers_only() {
    let servers = vec![
        mcp_server("alpha", "https://api.example.com/mcp/alpha"),
        mcp_server("beta", "https://api.example.com/mcp/beta"),
    ];
    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &servers,
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut config = plugin_config("p", explicit(&["s"]), PluginComponentRef::default());
    config.mcp_servers = PluginComponentRef {
        source: ComponentSource::Explicit,
        include: vec!["alpha".to_owned(), "missing".to_owned()],
        ..Default::default()
    };

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let mcp = bundle.get(".mcp.json").expect(".mcp.json emitted");
    let value: serde_json::Value = serde_json::from_slice(&mcp.bytes).expect("parse .mcp.json");
    let servers_obj = value
        .get("mcpServers")
        .and_then(serde_json::Value::as_object)
        .expect("mcpServers object");
    assert_eq!(
        servers_obj.len(),
        1,
        "only referenced-and-present servers are emitted",
    );
    let alpha = servers_obj.get("alpha").expect("alpha present");
    assert_eq!(alpha["type"], "http");
    assert_eq!(alpha["url"], "https://api.example.com/mcp/alpha");
    assert!(
        servers_obj.get("beta").is_none(),
        "an un-referenced server is not emitted",
    );
}

#[test]
fn mcp_file_absent_when_no_servers_resolve() {
    let servers = vec![mcp_server("alpha", "https://api.example.com/mcp/alpha")];
    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &servers,
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut config = plugin_config("p", explicit(&["s"]), PluginComponentRef::default());
    config.mcp_servers = PluginComponentRef {
        source: ComponentSource::Explicit,
        include: vec!["missing".to_owned()],
        ..Default::default()
    };

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    assert!(
        !bundle.contains_key(".mcp.json"),
        "no .mcp.json when every referenced server is missing",
    );
}

#[test]
fn mcp_file_omits_defined_but_disabled_server_without_error() {
    let servers = vec![mcp_server("alpha", "https://api.example.com/mcp/alpha")];
    let disabled: BTreeSet<String> = ["salesforce".to_owned()].into_iter().collect();
    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &servers,
        disabled_mcp_servers: &disabled,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut config = plugin_config("p", explicit(&["s"]), PluginComponentRef::default());
    config.mcp_servers = PluginComponentRef {
        source: ComponentSource::Explicit,
        include: vec!["alpha".to_owned(), "salesforce".to_owned()],
        ..Default::default()
    };

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let mcp = bundle
        .get(".mcp.json")
        .expect(".mcp.json emitted for the enabled server");
    let value: serde_json::Value = serde_json::from_slice(&mcp.bytes).expect("parse .mcp.json");
    let servers_obj = value
        .get("mcpServers")
        .and_then(serde_json::Value::as_object)
        .expect("mcpServers object");
    assert!(
        servers_obj.contains_key("alpha"),
        "enabled server is bundled"
    );
    assert!(
        !servers_obj.contains_key("salesforce"),
        "a defined-but-disabled server is quietly omitted, not bundled",
    );
}

#[test]
fn mcp_file_absent_when_only_referenced_server_is_disabled() {
    let disabled: BTreeSet<String> = ["salesforce".to_owned()].into_iter().collect();
    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &disabled,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut config = plugin_config("p", explicit(&["s"]), PluginComponentRef::default());
    config.mcp_servers = PluginComponentRef {
        source: ComponentSource::Explicit,
        include: vec!["salesforce".to_owned()],
        ..Default::default()
    };

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    assert!(
        !bundle.contains_key(".mcp.json"),
        "a sole disabled reference yields no .mcp.json, but does not error",
    );
}

#[test]
fn agent_md_carries_model_when_set() {
    let mut agent = agent_entry("modelled", "an agent with a model", None);
    agent.model = Some(systemprompt_identifiers::ModelId::new("claude-fable-5"));
    let agents = vec![agent];
    let content = BundleContent {
        skills: &[],
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config("p", PluginComponentRef::default(), explicit(&["modelled"]));

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let md = String::from_utf8(bundle["agents/modelled.md"].bytes.clone()).expect("utf8 agent md");
    assert!(
        md.contains("model: \"claude-fable-5\"\n"),
        "a non-empty model is emitted into the agent front matter: {md}",
    );
}

#[test]
fn agent_with_empty_model_omits_model_line() {
    let mut agent = agent_entry("blank_model", "no model", None);
    agent.model = Some(systemprompt_identifiers::ModelId::new(""));
    let agents = vec![agent];
    let content = BundleContent {
        skills: &[],
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config(
        "p",
        PluginComponentRef::default(),
        explicit(&["blank_model"]),
    );

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let md =
        String::from_utf8(bundle["agents/blank_model.md"].bytes.clone()).expect("utf8 agent md");
    assert!(
        !md.contains("model:"),
        "an empty model string is not emitted as a front-matter line: {md}",
    );
}

#[test]
fn skill_with_pathless_file_path_still_bundles_without_aux() {
    let skills = vec![skill_entry_at("lone_skill", "d", "body", "")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config(
        "p",
        explicit(&["lone_skill"]),
        PluginComponentRef::default(),
    );

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    assert!(
        bundle.contains_key("skills/lone-skill/SKILL.md"),
        "the SKILL.md is still emitted even when the file path has no parent directory",
    );
    assert!(
        !bundle
            .keys()
            .any(|k| k.starts_with("skills/lone-skill/scripts")),
        "a pathless skill yields no auxiliary files rather than panicking",
    );
}

#[cfg(unix)]
#[test]
fn an_unreadable_aux_file_fails_the_bundle_instead_of_silently_omitting_it() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let skill_dir = dir.path().join("skills").join("locked-skill");
    let scripts_dir = skill_dir.join("scripts");
    std::fs::create_dir_all(&scripts_dir).expect("create dirs");
    std::fs::write(scripts_dir.join("readable.txt"), b"visible").expect("write readable");
    std::fs::write(scripts_dir.join("unreadable.txt"), b"secret").expect("write unreadable");
    let skill_md_path = skill_dir.join("SKILL.md");
    std::fs::write(&skill_md_path, b"body").expect("write skill md");
    std::fs::set_permissions(
        scripts_dir.join("unreadable.txt"),
        std::fs::Permissions::from_mode(0o000),
    )
    .expect("lock file");

    let skills = vec![skill_entry_at(
        "locked_skill",
        "d",
        "body",
        &skill_md_path.to_string_lossy(),
    )];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config(
        "p",
        explicit(&["locked_skill"]),
        PluginComponentRef::default(),
    );

    let result = build_plugin_bundle(&config, &content);

    std::fs::set_permissions(
        scripts_dir.join("unreadable.txt"),
        std::fs::Permissions::from_mode(0o644),
    )
    .expect("unlock file");

    let error = result.expect_err("an aux file the bundle cannot read is not silently omitted");
    assert!(
        error.to_string().contains("unreadable.txt"),
        "the error names the file: {error}"
    );
}

#[cfg(unix)]
#[test]
fn a_plugin_whose_script_cannot_be_read_fails_the_catalogue() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let broken_dir = dir.path().join("broken-plugin");
    std::fs::create_dir_all(&broken_dir).expect("create broken plugin dir");
    let locked = broken_dir.join("setup.sh");
    std::fs::write(&locked, b"#!/bin/sh\necho hi\n").expect("write script");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).expect("lock script");

    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: dir.path(),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut services = ServicesConfig::default();
    let mut broken = plugin_config(
        "broken-plugin",
        explicit(&["s"]),
        PluginComponentRef::default(),
    );
    broken.scripts = vec![PluginScript {
        name: "setup".to_owned(),
        source: "setup.sh".to_owned(),
    }];
    services.plugins.insert("broken".to_owned(), broken);
    services.plugins.insert(
        "good".to_owned(),
        plugin_config(
            "good-plugin",
            explicit(&["s"]),
            PluginComponentRef::default(),
        ),
    );

    let result = plugin_bundles(&services, &content);

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).expect("unlock");

    let error = result.expect_err("a plugin whose script cannot be read fails the catalogue");
    assert!(
        error.to_string().contains("setup.sh"),
        "the error names the script: {error}"
    );
}

#[cfg(unix)]
#[test]
fn fingerprint_tolerates_a_dangling_symlink_under_plugins_root() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::os::unix::fs::symlink(
        dir.path().join("does-not-exist"),
        dir.path().join("dangling"),
    )
    .expect("create dangling symlink");

    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: dir.path(),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut services = ServicesConfig::default();
    services.plugins.insert(
        "demo".to_owned(),
        plugin_config(
            "demo-plugin",
            explicit(&["s"]),
            PluginComponentRef::default(),
        ),
    );

    let cache = MarketplaceCache::default();
    let bundles = cache
        .bundles(&services, &content)
        .expect("fingerprint ignores a dangling symlink");
    assert_eq!(
        bundles.len(),
        1,
        "a dangling symlink in the plugins root is skipped when fingerprinting, not fatal",
    );
}

#[test]
fn script_files_are_collected_and_generated_tracking_skipped() {
    let dir = tempfile::tempdir().expect("temp dir");
    let plugin_dir = dir.path().join("scripted-plugin");
    std::fs::create_dir_all(&plugin_dir).expect("create plugin dir");
    std::fs::write(plugin_dir.join("setup.sh"), b"#!/bin/sh\necho setup\n").expect("write script");

    let skills = vec![skill_entry("s", "d", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: dir.path(),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut config = plugin_config(
        "scripted-plugin",
        explicit(&["s"]),
        PluginComponentRef::default(),
    );
    config.scripts = vec![
        PluginScript {
            name: "setup".to_owned(),
            source: "setup.sh".to_owned(),
        },
        PluginScript {
            name: "tracker".to_owned(),
            source: "generated:tracking".to_owned(),
        },
        PluginScript {
            name: "absent".to_owned(),
            source: "does-not-exist.sh".to_owned(),
        },
    ];

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let setup = bundle
        .get("scripts/setup")
        .expect("on-disk script collected");
    assert!(setup.executable, "plugin scripts are executable");
    assert_eq!(setup.bytes, b"#!/bin/sh\necho setup\n");
    assert!(
        !bundle.contains_key("scripts/tracker"),
        "generated:tracking scripts are synthesised by the consumer, not bundled",
    );
    assert!(
        !bundle.contains_key("scripts/absent"),
        "a missing source file is silently skipped",
    );
}

fn artifact_entry(id: &str, name: &str) -> ArtifactEntry {
    ArtifactEntry {
        id: LibraryArtifactId::try_new(id).expect("artifact id"),
        name: name.to_owned(),
        description: format!("{name} description"),
        version: "1.0.0".to_owned(),
        mcp_tools: vec!["mcp__salesforce__soqlQuery".to_owned()],
        content: "<html>dashboard</html>".to_owned(),
        starred: true,
        sha256: zero_digest(),
        plugins: Vec::new(),
    }
}

#[test]
fn editing_an_artifact_body_reships_the_bundle() {
    let mut services = ServicesConfig::default();
    let mut config = plugin_config(
        "demo-plugin",
        PluginComponentRef::default(),
        PluginComponentRef::default(),
    );
    config.artifacts = explicit(&["salesforce-accounts"]);
    services.plugins.insert("demo".to_owned(), config);

    let before = vec![artifact_entry("salesforce-accounts", "Accounts")];
    let mut after = before.clone();
    after[0].content = "<html>edited dashboard</html>".to_owned();

    let cache = MarketplaceCache::default();
    let served = |artifacts: &[ArtifactEntry]| {
        let content = BundleContent {
            skills: &[],
            rules: &[],
            agents: &[],
            mcp_servers: &[],
            disabled_mcp_servers: &NO_DISABLED,
            artifacts,
            plugins_root: Path::new("/nonexistent/plugins"),
            managed_files: &BTreeMap::new(),
            managed_plugin_files: &std::collections::BTreeMap::new(),
        };
        let bundles = cache.bundles(&services, &content).expect("bundles");
        bundles
            .iter()
            .next()
            .expect("one bundle")
            .1
            .get("artifacts/salesforce-accounts.json")
            .expect("artifact is bundled")
            .bytes
            .clone()
    };

    assert_ne!(
        served(&before),
        served(&after),
        "an edited dashboard body must invalidate the bundle cache, not serve the stale copy"
    );
}

fn bundle_with_artifacts(
    artifacts: &[ArtifactEntry],
    selection: PluginComponentRef,
) -> PluginBundle {
    let content = BundleContent {
        skills: &[],
        rules: &[],
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts,
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let mut config = plugin_config(
        "demo-plugin",
        PluginComponentRef::default(),
        PluginComponentRef::default(),
    );
    config.artifacts = selection;
    build_plugin_bundle(&config, &content).expect("bundle")
}

#[test]
fn selected_artifacts_land_at_the_bundle_root_not_under_skills() {
    let artifacts = vec![artifact_entry("salesforce-accounts", "Accounts")];
    let bundle = bundle_with_artifacts(&artifacts, explicit(&["salesforce-accounts"]));

    let record = bundle
        .get("artifacts/salesforce-accounts.json")
        .expect("selected artifact is emitted at the bundle root");
    let parsed: serde_json::Value =
        serde_json::from_slice(&record.bytes).expect("record is valid json");

    assert_eq!(parsed["id"], "salesforce-accounts");
    assert_eq!(parsed["content"], "<html>dashboard</html>");
    assert_eq!(
        parsed["isStarred"], true,
        "field names track Cowork's create_artifact shape, not Rust casing"
    );
    assert_eq!(parsed["mcpTools"][0], "mcp__salesforce__soqlQuery");
    assert!(
        !bundle.keys().any(|p| p.starts_with("skills/")),
        "artifacts are first-class, never nested under a consuming skill"
    );
}

#[test]
fn unselected_artifacts_are_not_bundled() {
    let artifacts = vec![
        artifact_entry("salesforce-accounts", "Accounts"),
        artifact_entry("admin-users", "Users"),
    ];
    let bundle = bundle_with_artifacts(&artifacts, explicit(&["salesforce-accounts"]));

    assert!(bundle.contains_key("artifacts/salesforce-accounts.json"));
    assert!(
        !bundle.contains_key("artifacts/admin-users.json"),
        "selection is a distribution gate: an unselected artifact must not ship"
    );
}

#[test]
fn a_plugin_declaring_no_artifacts_bundles_none() {
    let artifacts = vec![artifact_entry("salesforce-accounts", "Accounts")];
    let bundle = bundle_with_artifacts(&artifacts, PluginComponentRef::default());

    assert!(
        !bundle.keys().any(|p| p.starts_with("artifacts/")),
        "the default selection is explicit-and-empty, so nothing ships by accident"
    );
}

#[test]
fn a_bundle_ships_an_install_manifest_and_the_raw_page_beside_each_record() {
    let artifacts = vec![
        artifact_entry("salesforce-accounts", "Accounts"),
        artifact_entry("admin-users", "Users"),
    ];
    let bundle = bundle_with_artifacts(
        &artifacts,
        explicit(&["salesforce-accounts", "admin-users"]),
    );

    let page = bundle
        .get("artifacts/salesforce-accounts.html")
        .expect("the page is emitted verbatim beside its record");
    assert_eq!(page.bytes, b"<html>dashboard</html>");

    let manifest: systemprompt_models::bridge::cowork_artifact::CoworkArtifactBundleManifest =
        serde_json::from_slice(
            &bundle
                .get("artifacts/manifest.json")
                .expect("the install manifest is emitted")
                .bytes,
        )
        .expect("manifest parses");
    let ids: Vec<&str> = manifest.artifacts.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["admin-users", "salesforce-accounts"]);
    assert_eq!(
        manifest.artifacts[1].mcp_tools,
        ["mcp__salesforce__soqlQuery"]
    );
    assert!(manifest.artifacts[1].is_starred);

    let raw: serde_json::Value = serde_json::from_slice(
        &bundle
            .get("artifacts/manifest.json")
            .expect("manifest")
            .bytes,
    )
    .expect("json");
    assert!(
        raw["artifacts"][0].get("content").is_none(),
        "the install manifest never embeds HTML"
    );
    assert_eq!(raw["artifacts"][0]["isStarred"], true);
}

fn rule_entry(id: &str, description: &str, instructions: &str) -> RuleEntry {
    RuleEntry {
        id: MarketplaceRuleId::try_new(id).expect("rule id"),
        name: RuleName::try_new(id.replace('_', " ")).expect("rule name"),
        description: description.to_owned(),
        file_path: format!("/nonexistent/rules/{id}/index.md"),
        tags: vec![],
        sha256: zero_digest(),
        instructions: instructions.to_owned(),
        hosts: Vec::new(),
        plugins: Vec::new(),
        publication: None,
    }
}

fn bundle_with_rules(rules: &[RuleEntry], config: &PluginConfig) -> PluginBundle {
    let content = BundleContent {
        skills: &[],
        rules,
        agents: &[],
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent/plugins"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    build_plugin_bundle(config, &content).expect("build bundle")
}

#[test]
fn build_plugin_bundle_emits_explicit_rules_as_kebab_markdown() {
    let rules = vec![
        rule_entry(
            "no_force_push",
            "never force-push",
            "Use --force-with-lease.",
        ),
        rule_entry("unselected_rule", "not included", "ignored"),
    ];
    let mut config = plugin_config(
        "demo-plugin",
        PluginComponentRef::default(),
        PluginComponentRef::default(),
    );
    config.rules = explicit(&["no_force_push"]);

    let bundle = bundle_with_rules(&rules, &config);

    let body = bundle
        .get("rules/no-force-push.md")
        .expect("selected rule is emitted at its kebab path");
    let text = String::from_utf8(body.bytes.clone()).expect("utf8 rule body");
    assert!(text.starts_with("---\nname: no-force-push\n"));
    assert!(text.contains("description: \"never force-push\""));
    assert!(text.contains("Use --force-with-lease."));
    assert!(!body.executable);
    assert!(!bundle.contains_key("rules/unselected-rule.md"));
}

#[test]
fn build_plugin_bundle_instance_rules_honour_exclude() {
    let rules = vec![
        rule_entry("keep_me", "kept", "body"),
        rule_entry("drop_me", "dropped", "body"),
    ];
    let mut config = plugin_config(
        "demo-plugin",
        PluginComponentRef::default(),
        PluginComponentRef::default(),
    );
    config.rules = PluginComponentRef {
        source: ComponentSource::Instance,
        exclude: vec!["drop_me".to_owned()],
        ..Default::default()
    };

    let bundle = bundle_with_rules(&rules, &config);

    assert!(bundle.contains_key("rules/keep-me.md"));
    assert!(!bundle.contains_key("rules/drop-me.md"));
}

#[test]
fn build_plugin_bundle_skips_rules_targeting_only_non_bundle_hosts() {
    let mut rule = rule_entry("codex_only", "codex", "body");
    rule.hosts = vec!["codex-cli".to_owned()];
    let mut config = plugin_config(
        "demo-plugin",
        PluginComponentRef::default(),
        PluginComponentRef::default(),
    );
    config.rules = explicit(&["codex_only"]);

    let bundle = bundle_with_rules(&[rule], &config);

    assert!(!bundle.contains_key("rules/codex-only.md"));
    assert!(!bundle_has_content(&bundle));
}

#[test]
fn build_plugin_bundle_no_rules_selected_emits_no_rules_dir() {
    let rules = vec![rule_entry("some_rule", "unused", "body")];
    let config = plugin_config(
        "demo-plugin",
        PluginComponentRef::default(),
        PluginComponentRef::default(),
    );

    let bundle = bundle_with_rules(&rules, &config);

    assert!(!bundle.keys().any(|k| k.starts_with("rules/")));
}

fn kit_bundle(agent_plugin: Option<&str>) -> String {
    let mut agent = agent_entry("sales", "the sales agent", Some("You sell."));
    agent.plugin = agent_plugin.map(PluginId::new);
    let agents = vec![agent];
    let skills = vec![
        skill_entry("crm_pipeline", "pipeline", "body"),
        skill_entry("team_messages", "messages", "body"),
    ];
    let servers = vec![mcp_server(
        "systemprompt",
        "https://api.example.com/mcp/systemprompt",
    )];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &agents,
        mcp_servers: &servers,
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &BTreeMap::new(),
    };
    let mut config = plugin_config(
        "sales",
        explicit(&["crm_pipeline", "team_messages"]),
        explicit(&["sales"]),
    );
    config.mcp_servers = explicit(&["systemprompt", "missing"]);
    let bundle = build_plugin_bundle(&config, &content).expect("build");
    String::from_utf8(bundle["agents/sales.md"].bytes.clone()).expect("utf8 agent md")
}

#[test]
fn agent_md_names_its_kit_when_the_plugin_is_its_own() {
    let md = kit_bundle(Some("sales"));
    assert!(
        md.contains("skills:\n  - \"crm-pipeline\"\n  - \"team-messages\"\n"),
        "the kit's skills are listed by bundle name: {md}",
    );
    assert!(
        md.contains("mcpServers:\n  - \"systemprompt\"\n"),
        "only the kit's resolvable servers are listed: {md}",
    );
    assert!(
        !md.contains("missing"),
        "an unknown server is not named: {md}"
    );
}

#[test]
fn agent_md_without_a_kit_plugin_has_no_scope_keys() {
    for plugin in [None, Some("other")] {
        let md = kit_bundle(plugin);
        assert!(!md.contains("skills:"), "no skills key: {md}");
        assert!(!md.contains("mcpServers:"), "no mcpServers key: {md}");
    }
}

#[test]
fn agent_md_names_each_skill_as_the_bundle_names_its_directory() {
    let mut agent = agent_entry("ops", "the ops agent", Some("You run ops."));
    agent.plugin = Some(PluginId::new("ops"));
    let agents = vec![agent];
    let skills = vec![skill_entry("Release_Notes", "notes", "body")];
    let content = BundleContent {
        skills: &skills,
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &BTreeMap::new(),
    };
    let config = plugin_config("ops", explicit(&["Release_Notes"]), explicit(&["ops"]));
    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let md = String::from_utf8(bundle["agents/ops.md"].bytes.clone()).expect("utf8 agent md");
    assert!(md.contains("  - \"Release-Notes\"\n"), "{md}");
    assert!(!md.contains("Release_Notes"), "{md}");
    let skill = String::from_utf8(bundle["skills/Release-Notes/SKILL.md"].bytes.clone())
        .expect("utf8 skill md");
    assert!(skill.contains("name: Release-Notes\n"), "{skill}");
}

#[test]
fn agent_md_carries_the_tool_and_eager_filters() {
    let mut agent = agent_entry("lean", "an agent with an eager set", None);
    agent.tools = systemprompt_models::plugin::ToolPatterns {
        include: Vec::new(),
        exclude: vec!["shell".to_owned()],
    };
    agent.eager = systemprompt_models::plugin::ToolPatterns {
        include: vec!["read".to_owned(), "docs_*".to_owned()],
        exclude: Vec::new(),
    };
    let agents = vec![agent];
    let content = BundleContent {
        skills: &[],
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config("p", PluginComponentRef::default(), explicit(&["lean"]));

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let md = String::from_utf8(bundle["agents/lean.md"].bytes.clone()).expect("utf8 agent md");
    assert!(
        md.contains("tools:\n  deny:\n    - \"shell\"\n"),
        "the tools filter is written as allow and deny lists: {md}",
    );
    assert!(
        md.contains("eager:\n  allow:\n    - \"read\"\n    - \"docs_*\"\n"),
        "the eager filter reaches a bundled agent's front matter: {md}",
    );
}

#[test]
fn agent_without_filters_omits_both_keys() {
    let agents = vec![agent_entry("plain", "no filters", None)];
    let content = BundleContent {
        skills: &[],
        rules: &[],
        agents: &agents,
        mcp_servers: &[],
        disabled_mcp_servers: &NO_DISABLED,
        artifacts: &[],
        plugins_root: Path::new("/nonexistent"),
        managed_files: &BTreeMap::new(),
        managed_plugin_files: &std::collections::BTreeMap::new(),
    };
    let config = plugin_config("p", PluginComponentRef::default(), explicit(&["plain"]));

    let bundle = build_plugin_bundle(&config, &content).expect("build");
    let md = String::from_utf8(bundle["agents/plain.md"].bytes.clone()).expect("utf8 agent md");
    assert!(
        !md.contains("tools:") && !md.contains("eager:"),
        "an agent with no filter signs byte for byte as before: {md}",
    );
}
