use serde_json::json;
use systemprompt_device::protocol::names::sha256_hex;
use systemprompt_harness::projection::{
    BundleFiles, Counts, DefaultTheme, Projection, wanted_bundle_files,
};
use systemprompt_identifiers::PluginId;
use systemprompt_models::bridge::manifest::ThemeMode;

use crate::projection::fixtures::{self, projected, skill};

fn dirs(projection: &Projection) -> Vec<String> {
    projection
        .skills
        .as_ref()
        .map(|set| set.files.iter().map(|file| file.dir.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn a_host_that_is_not_enabled_projects_nothing() {
    let files = BundleFiles::new();
    for enabled in [json!(["claude-code"]), json!([])] {
        let manifest = fixtures::manifest(
            json!({ "enabled_hosts": enabled, "skills": [skill("kept", json!({}))] }),
        );
        let projection = projected(&manifest, &files);
        assert!(!projection.enabled);
        assert!(projection.skills.is_none());
        assert_eq!(projection.counts, Counts::default());
        assert_eq!(
            wanted_bundle_files(&manifest, &systemprompt_identifiers::HostId::new("harness")),
            Vec::<(
                PluginId,
                String,
                systemprompt_models::bridge::ids::Sha256Digest
            )>::new()
        );
    }
}

#[test]
fn skills_need_the_host_a_body_and_a_plain_id() {
    let manifest = fixtures::manifest(json!({ "skills": [
        skill("kept", json!({})),
        skill("other", json!({ "hosts": ["claude-code"] })),
        skill("named", json!({ "hosts": ["claude-code", "harness"] })),
        skill("bare", json!({ "instructions": " " })),
        skill("-lead", json!({})),
    ] }));
    let projection = projected(&manifest, &BundleFiles::new());
    assert_eq!(dirs(&projection), ["kept", "named"]);
    assert_eq!(projection.counts.skills, 2);
    assert_eq!(projection.warnings.len(), 1);
    assert_eq!(
        projection
            .skills
            .as_ref()
            .map(|set| set.marketplaces.clone()),
        Some(vec!["alpha-local".to_owned(), "astound-commons".to_owned()])
    );
}

#[test]
fn no_skills_at_all_removes_everything_but_unselected_skills_keep_an_empty_ledger() {
    let none = fixtures::manifest(json!({}));
    assert!(projected(&none, &BundleFiles::new()).skills.is_none());
    let elsewhere = fixtures::manifest(
        json!({ "skills": [skill("other", json!({ "hosts": ["claude-code"] }))] }),
    );
    let projection = projected(&elsewhere, &BundleFiles::new());
    assert_eq!(projection.skills.map(|set| set.files.len()), Some(0));
}

#[test]
fn a_shared_directory_or_an_unnameable_id_keeps_the_first() {
    let manifest = fixtures::manifest(json!({ "skills": [
        skill("a_b", json!({})),
        skill("a-b", json!({})),
        skill("a.b", json!({}))
    ] }));
    let projection = projected(&manifest, &BundleFiles::new());
    assert_eq!(dirs(&projection), ["a-b"]);
    assert_eq!(
        projection
            .skills
            .as_ref()
            .map(|set| set.files[0].id.as_str()),
        Some("a_b")
    );
    assert_eq!(projection.warnings.len(), 2);
}

#[test]
fn owners_publications_governance_and_rules() {
    let manifest = fixtures::manifest(json!({
        "skills": [
            skill("alpha_notes", json!({
                "plugins": ["alpha-tools"],
                "publication": {
                    "bundle_digest": sha256_hex(b"bundle"),
                    "generation": 1,
                    "publication_id": "750981ce-807d-4c97-8607-0d510dd51a63",
                    "resource_id": "1d1ee2f7-5968-48c6-abc6-2c993721f681",
                    "revision_id": "802c1429-27ed-4274-afd9-51e2ed79ea79"
                }
            })),
            skill("who_am_i", json!({
                "source": { "plugin_id": "commons", "path": "skills/who-am-i/SKILL.md" },
                "plugins": ["x"]
            })),
            skill("loose", json!({})),
        ],
        "plugins": [
            { "id": "alpha-tools", "hooks": { "governance": false } },
            { "id": "commons", "hooks": { "governance": true, "judge": true } }
        ],
        "rules": [
            { "id": "conventions", "name": "Conventions", "instructions": "Be kind.", "hosts": ["harness"] }
        ]
    }));
    let projection = projected(&manifest, &BundleFiles::new());
    assert_eq!(
        projection.governance_plugin.as_ref().map(PluginId::as_str),
        Some("commons")
    );
    let owners: Vec<(&str, &str)> = projection
        .skill_owners
        .iter()
        .map(|(s, p)| (s.as_str(), p.as_str()))
        .collect();
    assert_eq!(
        owners,
        [("alpha_notes", "alpha-tools"), ("who_am_i", "commons")]
    );
    assert_eq!(projection.publications.len(), 1);
    assert_eq!(projection.publications[0].dir, "alpha-notes");
    assert_eq!(
        projection.skill_dir(&projection.publications[0].skill),
        Some("alpha-notes")
    );
    assert_eq!(projection.counts.rules, 1);
    assert!(
        projection
            .rules_block
            .as_deref()
            .is_some_and(|block| block.contains("## Conventions\n\nBe kind.\n"))
    );
    let applied = projection.applied();
    assert_eq!(applied.counts, projection.counts);
    assert_eq!(applied.instance_key.as_str(), "alpha");
}

#[test]
fn defaults_take_the_first_marketplace_and_the_theme_needs_its_file() {
    let theme = "{ \"base\": {} }\n";
    let theme_path = "hosts/harness/themes/astound.json";
    let sha = sha256_hex(theme.as_bytes());
    let manifest = fixtures::manifest(json!({
        "plugins": [{ "id": "commons", "files": [{ "path": theme_path, "sha256": sha }] }],
        "marketplaces": [
            { "id": "first", "harness": {
                "defaults": { "model": "systemprompt/claude-sonnet-5-5", "share": "disabled" }
            } },
            { "id": "second", "harness": {
                "defaults": { "model": "systemprompt/other", "small_model": "s" },
                "themes": [{ "name": "astound", "sha": sha }],
                "default_theme": "astound",
                "theme_mode": "dark"
            } }
        ]
    }));
    let without = projected(&manifest, &BundleFiles::new());
    assert_eq!(
        serde_json::Value::Object(without.defaults.clone()),
        json!({ "model": "claude-sonnet-5-5", "share": "disabled", "small_model": "s" })
    );
    assert_eq!(without.default_theme, None);
    assert_eq!(without.warnings.len(), 1);
    let mut files = BundleFiles::new();
    files.insert(
        &PluginId::new("commons"),
        theme_path,
        theme.as_bytes().to_vec(),
    );
    let with = projected(&manifest, &files);
    assert_eq!(
        with.default_theme,
        Some(DefaultTheme {
            name: "astound".to_owned(),
            mode: Some(ThemeMode::Dark)
        })
    );
    assert_eq!(with.bundle_files.len(), 1);
    assert_eq!(
        wanted_bundle_files(&manifest, &systemprompt_identifiers::HostId::new("harness")).len(),
        1
    );
}

#[test]
fn plan_is_total_on_odd_entries() {
    let manifest = fixtures::manifest(json!({
        "skills": [
            skill("_", json!({})),
            skill("x", json!({ "frontmatter": { "k": { "deep": [1, { "z": null }] } } }))
        ],
        "managed_mcp_servers": [{ "name": "", "url": "not a url" }],
        "plugins": [{ "id": ".hidden", "files": [{ "path": "agents/a.md", "sha256": sha256_hex(b"a") }] }],
        "rules": [{ "id": "r", "name": "r", "instructions": "", "hosts": ["harness"] }]
    }));
    let projection = projected(&manifest, &BundleFiles::new());
    assert!(projection.enabled);
    assert_eq!(dirs(&projection), ["x"]);
    assert_eq!(
        projection.mcp,
        Vec::<systemprompt_harness::projection::ManagedMcp>::new()
    );
    assert_eq!(
        projection.bundle_files,
        Vec::<systemprompt_harness::projection::BundleFile>::new()
    );
    assert_eq!(projection.counts.rules, 1);
}

fn agent(id: &str, patch: serde_json::Value) -> serde_json::Value {
    let mut base = json!({
        "id": id,
        "name": id,
        "display_name": id,
        "description": "Sells.",
        "version": "1.0.0",
        "endpoint": "",
        "enabled": true,
        "is_default": false,
        "is_primary": false,
        "system_prompt": "You sell.",
        "mcp_servers": { "include": ["systemprompt", "absent"] },
    });
    fixtures::merge(&mut base, patch);
    base
}

fn kit_manifest(agents: serde_json::Value) -> systemprompt_device::protocol::manifest::Manifest {
    fixtures::manifest(json!({
        "skills": [
            skill("crm_pipeline", json!({ "plugins": ["sales"] })),
            skill("seo_report", json!({ "plugins": ["content"] })),
        ],
        "managed_mcp_servers": [
            { "id": "systemprompt", "name": "systemprompt", "url": "https://sp.example.com/api/v1/mcp/systemprompt/mcp" }
        ],
        "agents": agents,
    }))
}

#[test]
fn a_manifest_agent_naming_its_kit_is_projected_with_its_scope() {
    let manifest = kit_manifest(json!([agent("sales", json!({ "plugin": "sales" }))]));
    let projection = projected(&manifest, &BundleFiles::new());
    let file = projection
        .bundle_files
        .iter()
        .find(|file| file.path == "agents/sales.md")
        .expect("the kit agent is projected");
    let md = String::from_utf8(file.bytes.clone()).expect("utf8");
    assert!(md.starts_with("---\nmode: subagent\nname: sales\n"), "{md}");
    assert!(md.contains("skills:\n  - \"crm-pipeline\"\n"), "{md}");
    assert!(
        !md.contains("seo-report"),
        "another plugin's skill is not named: {md}"
    );
    assert!(md.contains("mcpServers:\n  - \"systemprompt\"\n"), "{md}");
    assert!(
        !md.contains("absent"),
        "an unmanaged server is not named: {md}"
    );
    assert!(md.ends_with("You sell.\n"), "{md}");
    assert_eq!(projection.counts.agents, 1);
}

#[test]
fn a_manifest_agent_without_a_kit_or_disabled_is_not_projected() {
    let manifest = kit_manifest(json!([
        agent("loose", json!({})),
        agent("off", json!({ "plugin": "sales", "enabled": false })),
    ]));
    let projection = projected(&manifest, &BundleFiles::new());
    assert_eq!(
        projection.bundle_files,
        Vec::<systemprompt_harness::projection::BundleFile>::new()
    );
    assert_eq!(projection.counts.agents, 0);
    assert!(projection.warnings.is_empty(), "{:?}", projection.warnings);
}

#[test]
fn a_bundle_agent_file_wins_over_the_manifest_agent() {
    let bundled = "---\nname: sales\n---\n\nFrom the bundle.\n";
    let manifest = fixtures::manifest(json!({
        "agents": [agent("sales", json!({ "plugin": "sales" }))],
        "plugins": [{ "id": "sales", "files": [
            { "path": "agents/sales.md", "sha256": sha256_hex(bundled.as_bytes()) }
        ] }],
    }));
    let mut files = BundleFiles::new();
    files.insert(
        &PluginId::new("sales"),
        "agents/sales.md",
        bundled.as_bytes().to_vec(),
    );
    let projection = projected(&manifest, &files);
    assert_eq!(projection.bundle_files.len(), 1);
    let file = projection.bundle_files.first().expect("one agent file");
    let md = String::from_utf8(file.bytes.clone()).expect("utf8");
    assert!(md.contains("From the bundle."), "{md}");
}
