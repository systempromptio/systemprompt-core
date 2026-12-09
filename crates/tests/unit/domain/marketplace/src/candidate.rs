use std::collections::BTreeSet;

use systemprompt_identifiers::MarketplaceId;
use systemprompt_manifest::services::MarketplaceAccess;
use systemprompt_marketplace::{
    MarketplaceCandidate, MarketplaceError, MarketplaceFilterError, MarketplaceMembership,
};
use systemprompt_models::bridge::manifest::{
    AgentEntry, ArtifactEntry, HookEntry, ManagedMcpServer, RuleEntry, SkillEntry,
};

use crate::plugin;
use systemprompt_models::bridge::manifest::PluginEntry;

fn candidate(
    plugins: Vec<PluginEntry>,
    skills: Vec<SkillEntry>,
    agents: Vec<AgentEntry>,
    hooks: Vec<HookEntry>,
    managed_mcp_servers: Vec<ManagedMcpServer>,
    artifacts: Vec<ArtifactEntry>,
) -> MarketplaceCandidate {
    MarketplaceCandidate {
        plugins,
        skills,
        agents,
        hooks,
        managed_mcp_servers,
        artifacts,
        ..MarketplaceCandidate::default()
    }
}

fn skill(id: &str) -> SkillEntry {
    use systemprompt_identifiers::{SkillId, SkillName};
    use systemprompt_models::bridge::ids::Sha256Digest;
    SkillEntry {
        publication: None,
        id: SkillId::try_new(id).expect("valid skill id"),
        name: SkillName::try_new(id).expect("valid skill name"),
        description: String::new(),
        file_path: String::new(),
        tags: vec![],
        sha256: Sha256Digest::try_new(
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .expect("valid zero digest"),
        instructions: Some(String::new()),
        source: None,
        hosts: Vec::new(),
        plugins: Vec::new(),
        frontmatter: None,
    }
}

fn agent(id: &str) -> AgentEntry {
    use systemprompt_identifiers::{AgentId, AgentName};
    AgentEntry {
        id: AgentId::new(id),
        name: AgentName::try_new(id).expect("valid agent name"),
        display_name: id.to_owned(),
        description: String::new(),
        version: "1.0.0".into(),
        endpoint: format!("https://api.example.com/agents/{id}"),
        enabled: true,
        is_default: false,
        is_primary: false,
        provider: None,
        model: None,
        mcp_servers: Default::default(),
        skills: Default::default(),
        tags: vec![],
        system_prompt: None,
        plugin: None,
        tools: Default::default(),
        eager: Default::default(),
    }
}

fn hook(id: &str) -> HookEntry {
    use systemprompt_identifiers::HookId;
    use systemprompt_models::bridge::ids::Sha256Digest;
    use systemprompt_models::hooks::HookEvent;
    HookEntry {
        id: HookId::new(id),
        name: id.to_owned(),
        description: String::new(),
        version: "1.0.0".into(),
        event: HookEvent::PreToolUse,
        matcher: "*".into(),
        command: String::new(),
        is_async: false,
        timeout: None,
        category: Default::default(),
        tags: vec![],
        sha256: Sha256Digest::try_new(
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .expect("valid zero digest"),
    }
}

fn artifact(id: &str) -> ArtifactEntry {
    use systemprompt_identifiers::LibraryArtifactId;
    use systemprompt_models::bridge::ids::Sha256Digest;
    ArtifactEntry {
        id: LibraryArtifactId::try_new(id).expect("valid artifact id"),
        name: id.to_owned(),
        description: String::new(),
        version: "1".into(),
        mcp_tools: vec!["mcp__x__y".to_owned()],
        content: "<table></table>".into(),
        starred: true,
        sha256: Sha256Digest::try_new(
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .expect("valid zero digest"),
        plugins: Vec::new(),
    }
}

fn mcp_server(name: &str) -> ManagedMcpServer {
    use systemprompt_identifiers::{McpServerId, ValidatedUrl};
    ManagedMcpServer {
        id: systemprompt_identifiers::McpServerId::try_new(name).expect("valid McpServerId"),
        name: McpServerId::try_new(name).expect("valid mcp name"),
        url: ValidatedUrl::try_new(format!("https://api.example.com/mcp/{name}"))
            .expect("valid url"),
        transport: Some("http".into()),
        headers: None,
        oauth: None,
        tool_policy: None,
        toolsets: Vec::new(),
    }
}

#[test]
fn default_candidate_is_empty() {
    assert!(MarketplaceCandidate::default().is_empty());
}

#[test]
fn candidate_with_only_skills_is_not_empty() {
    let c = candidate(
        vec![],
        vec![skill("my-skill")],
        vec![],
        vec![],
        vec![],
        vec![],
    );
    assert!(!c.is_empty());
    assert_eq!(c.skills.len(), 1);
    assert!(c.skills.iter().any(|s| s.id.as_str() == "my-skill"));
}

#[test]
fn candidate_with_only_agents_is_not_empty() {
    let c = candidate(
        vec![],
        vec![],
        vec![agent("my-agent")],
        vec![],
        vec![],
        vec![],
    );
    assert!(!c.is_empty());
    assert_eq!(c.agents.len(), 1);
    assert!(c.agents.iter().any(|a| a.id.as_str() == "my-agent"));
}

#[test]
fn candidate_with_only_hooks_is_not_empty() {
    let c = candidate(
        vec![],
        vec![],
        vec![],
        vec![hook("my-hook")],
        vec![],
        vec![],
    );
    assert!(!c.is_empty());
    assert_eq!(c.hooks.len(), 1);
    assert!(c.hooks.iter().any(|h| h.id.as_str() == "my-hook"));
}

#[test]
fn candidate_with_only_mcp_is_not_empty() {
    let c = candidate(
        vec![],
        vec![],
        vec![],
        vec![],
        vec![mcp_server("my-mcp")],
        vec![],
    );
    assert!(!c.is_empty());
    assert_eq!(c.managed_mcp_servers.len(), 1);
    assert!(
        c.managed_mcp_servers
            .iter()
            .any(|s| s.name.as_str() == "my-mcp")
    );
}

#[test]
fn candidate_with_only_plugins_is_not_empty() {
    let c = candidate(
        vec![plugin("my-plugin")],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
    );
    assert!(!c.is_empty());
    assert_eq!(c.plugins.len(), 1);
    assert!(c.plugins.iter().any(|p| p.id.as_str() == "my-plugin"));
}

#[test]
fn candidate_with_only_artifacts_is_not_empty() {
    let c = candidate(
        vec![],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![artifact("pipeline")],
    );
    assert!(!c.is_empty());
    assert_eq!(c.artifacts.len(), 1);
    assert!(c.artifacts.iter().any(|a| a.id.as_str() == "pipeline"));
}

#[test]
fn with_membership_attaches_access_and_owners() {
    let access = MarketplaceAccess {
        default_included: true,
        roles: vec!["admin".into()],
        rules: vec![],
        attributes: Default::default(),
        justification: None,
    };
    let mut membership = MarketplaceMembership::default();
    membership
        .access
        .insert(MarketplaceId::new("test-market"), access);
    membership.plugins.insert(
        systemprompt_identifiers::PluginId::new("p"),
        BTreeSet::from([MarketplaceId::new("test-market")]),
    );

    let c = MarketplaceCandidate::default().with_membership(membership);

    assert_eq!(
        c.membership.all_ids(),
        BTreeSet::from([MarketplaceId::new("test-market")]),
    );
    let a = &c.membership.access[&MarketplaceId::new("test-market")];
    assert!(a.default_included);
    assert_eq!(a.roles, vec!["admin".to_owned()]);
}

#[test]
fn with_membership_of_two_marketplaces_keeps_both() {
    let mut membership = MarketplaceMembership::default();
    for id in ["alpha", "beta"] {
        membership
            .access
            .insert(MarketplaceId::new(id), MarketplaceAccess::default());
    }
    let c = MarketplaceCandidate::default().with_membership(membership);
    assert_eq!(
        c.membership.all_ids(),
        BTreeSet::from([MarketplaceId::new("alpha"), MarketplaceId::new("beta")]),
    );
}

#[test]
fn entry_lists_leave_membership_empty() {
    let c = candidate(vec![plugin("p")], vec![], vec![], vec![], vec![], vec![]);
    assert!(c.membership.is_empty());
    assert!(!c.is_empty());
}

fn keep(
    plugins: &[&str],
    skills: &[&str],
    agents: &[&str],
    hooks: &[&str],
    mcp_servers: &[&str],
) -> systemprompt_marketplace::EntryKeepSets {
    use systemprompt_identifiers::{AgentId, HookId, McpServerId, PluginId, SkillId};
    systemprompt_marketplace::EntryKeepSets {
        plugins: plugins
            .iter()
            .map(|s| PluginId::try_new(*s).expect("valid plugin id"))
            .collect(),
        skills: skills
            .iter()
            .map(|s| SkillId::try_new(*s).expect("valid skill id"))
            .collect(),
        agents: agents.iter().map(|s| AgentId::new(*s)).collect(),
        hooks: hooks.iter().map(|s| HookId::new(*s)).collect(),
        mcp_servers: mcp_servers
            .iter()
            .map(|s| McpServerId::try_new(*s).expect("valid McpServerId"))
            .collect(),
        marketplaces: std::collections::HashSet::new(),
    }
}

#[test]
fn retain_entries_shrinks_every_entry_list() {
    let mut c = candidate(
        vec![plugin("p1"), plugin("p2")],
        vec![skill("s1"), skill("s2")],
        vec![agent("a1"), agent("a2")],
        vec![hook("h1"), hook("h2")],
        vec![mcp_server("m1"), mcp_server("m2")],
        vec![],
    );
    c.retain_entries(&keep(&["p1"], &["s2"], &["a1"], &["h2"], &["m1"]));

    assert_eq!(c.plugins.len(), 1);
    assert_eq!(c.plugins[0].id.as_str(), "p1");
    assert_eq!(c.skills.len(), 1);
    assert_eq!(c.skills[0].id.as_str(), "s2");
    assert_eq!(c.agents.len(), 1);
    assert_eq!(c.agents[0].id.as_str(), "a1");
    assert_eq!(c.hooks.len(), 1);
    assert_eq!(c.hooks[0].id.as_str(), "h2");
    assert_eq!(c.managed_mcp_servers.len(), 1);
    assert_eq!(c.managed_mcp_servers[0].name.as_str(), "m1");
}

#[test]
fn retain_entries_prunes_artifacts_of_dropped_plugins() {
    use std::collections::{BTreeMap, BTreeSet};
    use systemprompt_identifiers::{LibraryArtifactId, PluginId};

    let owners: BTreeMap<LibraryArtifactId, BTreeSet<PluginId>> = [
        (
            LibraryArtifactId::try_new("kept-artifact").expect("valid id"),
            BTreeSet::from([PluginId::try_new("p1").expect("valid id")]),
        ),
        (
            LibraryArtifactId::try_new("orphaned-artifact").expect("valid id"),
            BTreeSet::from([PluginId::try_new("p2").expect("valid id")]),
        ),
    ]
    .into();
    let mut c = candidate(
        vec![plugin("p1"), plugin("p2")],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![artifact("kept-artifact"), artifact("orphaned-artifact")],
    )
    .with_artifact_owners(owners);

    c.retain_entries(&keep(&["p1"], &[], &[], &[], &[]));

    assert_eq!(c.artifacts.len(), 1);
    assert_eq!(c.artifacts[0].id.as_str(), "kept-artifact");
}

#[test]
fn retain_entries_leaves_assembly_context_untouched() {
    let mut membership = MarketplaceMembership::default();
    membership.access.insert(
        MarketplaceId::new("test-market"),
        MarketplaceAccess::default(),
    );
    let mut c = candidate(vec![plugin("p1")], vec![], vec![], vec![], vec![], vec![])
        .with_membership(membership);
    c.diagnostics.push("assembly warning".to_owned());

    c.retain_entries(&keep(&[], &[], &[], &[], &[]));

    assert!(c.plugins.is_empty());
    assert_eq!(
        c.membership.all_ids(),
        BTreeSet::from([MarketplaceId::new("test-market")]),
    );
    assert_eq!(c.diagnostics, vec!["assembly warning".to_owned()]);
}

#[test]
fn into_manifest_parts_carries_membership_into_filter_context() {
    let mut membership = MarketplaceMembership::default();
    membership
        .access
        .insert(MarketplaceId::new("alpha"), MarketplaceAccess::default());
    let c = candidate(vec![plugin("p1")], vec![], vec![], vec![], vec![], vec![])
        .with_membership(membership);

    let (entries, context) = c.into_manifest_parts();

    assert_eq!(entries.plugins.len(), 1);
    assert_eq!(
        context.membership.all_ids(),
        BTreeSet::from([MarketplaceId::new("alpha")]),
    );
}

#[test]
fn filter_error_variants_debug() {
    let variants = [MarketplaceFilterError::Backend("x".into())];
    for v in &variants {
        let _ = format!("{v:?}");
    }
}

#[test]
fn marketplace_error_variants_debug() {
    let variants: Vec<MarketplaceError> = vec![
        MarketplaceError::NotFound(MarketplaceId::new("missing")),
        MarketplaceError::NoDefault,
        MarketplaceError::PluginUnconfigured {
            plugin: systemprompt_identifiers::PluginId::new("fail"),
        },
        MarketplaceError::Signing(systemprompt_security::ManifestSigningError::KeyMissing),
        MarketplaceError::Filter(MarketplaceFilterError::Backend("b".into())),
    ];
    for v in &variants {
        let _ = format!("{v:?}");
    }
}

#[test]
fn into_manifest_parts_routes_skill_owners_to_filter_context() {
    use std::collections::{BTreeMap, BTreeSet};
    use systemprompt_identifiers::{PluginId, SkillId};

    let owners: BTreeMap<SkillId, BTreeSet<PluginId>> = [(
        SkillId::try_new("owned_skill").expect("valid id"),
        BTreeSet::from([PluginId::try_new("p1").expect("valid id")]),
    )]
    .into();
    let c = candidate(
        vec![plugin("p1")],
        vec![skill("owned_skill")],
        vec![],
        vec![],
        vec![],
        vec![],
    )
    .with_skill_owners(owners);

    let (entries, context) = c.into_manifest_parts();

    assert_eq!(entries.skills.len(), 1);
    assert_eq!(context.skill_owners.len(), 1);
    assert!(
        context
            .skill_owners
            .contains_key(&SkillId::try_new("owned_skill").expect("valid id"))
    );
    // The context copy drives filtering; the stamped copy is what the bridge
    // reads to group its listing. Both must be populated.
    assert_eq!(
        entries.skills[0].plugins,
        vec![PluginId::try_new("p1").expect("valid id")]
    );
}

#[test]
fn into_manifest_parts_stamps_artifact_owners_onto_entries() {
    use std::collections::{BTreeMap, BTreeSet};
    use systemprompt_identifiers::{LibraryArtifactId, PluginId};

    let id = LibraryArtifactId::try_new("dash").expect("valid id");
    let owners: BTreeMap<LibraryArtifactId, BTreeSet<PluginId>> = [(
        id.clone(),
        BTreeSet::from([
            PluginId::try_new("p1").expect("valid id"),
            PluginId::try_new("p2").expect("valid id"),
        ]),
    )]
    .into();
    let c = candidate(
        vec![plugin("p1"), plugin("p2")],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![artifact("dash")],
    )
    .with_artifact_owners(owners);

    let (entries, _) = c.into_manifest_parts();

    assert_eq!(
        entries.artifacts[0].plugins,
        vec![
            PluginId::try_new("p1").expect("valid id"),
            PluginId::try_new("p2").expect("valid id")
        ],
        "an artifact two plugins ship names both"
    );
}

// A plugin the access filter removed must not surface as an owner: the entry
// would otherwise advertise a grant the user does not hold.
#[test]
fn into_manifest_parts_drops_owners_that_did_not_survive_filtering() {
    use std::collections::{BTreeMap, BTreeSet};
    use systemprompt_identifiers::{LibraryArtifactId, PluginId};

    let id = LibraryArtifactId::try_new("dash").expect("valid id");
    let owners: BTreeMap<LibraryArtifactId, BTreeSet<PluginId>> = [(
        id,
        BTreeSet::from([
            PluginId::try_new("p1").expect("valid id"),
            PluginId::try_new("gone").expect("valid id"),
        ]),
    )]
    .into();
    let c = candidate(
        vec![plugin("p1")],
        vec![],
        vec![],
        vec![],
        vec![],
        vec![artifact("dash")],
    )
    .with_artifact_owners(owners);

    let (entries, _) = c.into_manifest_parts();

    assert_eq!(
        entries.artifacts[0].plugins,
        vec![PluginId::try_new("p1").expect("valid id")]
    );
}

#[test]
fn retain_entries_leaves_skill_owners_untouched() {
    use std::collections::{BTreeMap, BTreeSet};
    use systemprompt_identifiers::{PluginId, SkillId};

    let owners: BTreeMap<SkillId, BTreeSet<PluginId>> = [(
        SkillId::try_new("dropped_skill").expect("valid id"),
        BTreeSet::from([PluginId::try_new("p1").expect("valid id")]),
    )]
    .into();
    let mut c = candidate(
        vec![plugin("p1")],
        vec![skill("dropped_skill")],
        vec![],
        vec![],
        vec![],
        vec![],
    )
    .with_skill_owners(owners);

    c.retain_entries(&keep(&["p1"], &[], &[], &[], &[]));

    assert!(c.skills.is_empty());
    assert_eq!(
        c.skill_owners.len(),
        1,
        "ownership is assembly context, not an entry list"
    );
}

fn rule(id: &str) -> RuleEntry {
    use systemprompt_identifiers::{MarketplaceRuleId, RuleName};
    use systemprompt_models::bridge::ids::Sha256Digest;
    RuleEntry {
        id: MarketplaceRuleId::try_new(id).expect("valid rule id"),
        name: RuleName::try_new(id).expect("valid rule name"),
        description: String::new(),
        file_path: String::new(),
        tags: vec![],
        sha256: Sha256Digest::try_new(
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .expect("valid zero digest"),
        instructions: String::new(),
        hosts: Vec::new(),
        plugins: Vec::new(),
        publication: None,
    }
}

fn candidate_with_rule_owners(
    plugins: Vec<PluginEntry>,
    rules: Vec<RuleEntry>,
    owners: &[(&str, &[&str])],
) -> MarketplaceCandidate {
    use std::collections::{BTreeMap, BTreeSet as OwnerSet};
    use systemprompt_identifiers::{MarketplaceRuleId, PluginId};

    let rule_owners = owners
        .iter()
        .map(|(rule_id, plugin_ids)| {
            (
                MarketplaceRuleId::try_new(*rule_id).expect("valid rule id"),
                plugin_ids
                    .iter()
                    .map(|p| PluginId::try_new(*p).expect("valid plugin id"))
                    .collect::<OwnerSet<_>>(),
            )
        })
        .collect::<BTreeMap<_, _>>();

    MarketplaceCandidate {
        plugins,
        rules,
        rule_owners,
        ..MarketplaceCandidate::default()
    }
}

#[test]
fn candidate_with_only_rules_is_not_empty() {
    let c = MarketplaceCandidate {
        rules: vec![rule("no-force-push")],
        ..MarketplaceCandidate::default()
    };
    assert!(!c.is_empty());
}

#[test]
fn prune_orphaned_rules_keeps_a_rule_with_a_surviving_owner() {
    let mut c = candidate_with_rule_owners(
        vec![plugin("kept-plugin")],
        vec![rule("no-force-push")],
        &[("no-force-push", &["kept-plugin", "filtered-plugin"])],
    );

    c.prune_orphaned_rules();

    assert_eq!(c.rules.len(), 1);
}

#[test]
fn prune_orphaned_rules_drops_a_rule_whose_every_owner_was_filtered_out() {
    let mut c = candidate_with_rule_owners(
        vec![plugin("kept-plugin")],
        vec![rule("no-force-push")],
        &[("no-force-push", &["filtered-plugin"])],
    );

    c.prune_orphaned_rules();

    assert!(c.rules.is_empty());
}

#[test]
fn prune_orphaned_rules_drops_a_rule_no_plugin_claims() {
    let mut c =
        candidate_with_rule_owners(vec![plugin("kept-plugin")], vec![rule("unowned-rule")], &[]);

    c.prune_orphaned_rules();

    assert!(c.rules.is_empty());
}

#[test]
fn into_manifest_parts_stamps_surviving_owners_onto_each_rule() {
    let c = candidate_with_rule_owners(
        vec![plugin("kept-plugin")],
        vec![rule("no-force-push")],
        &[("no-force-push", &["kept-plugin", "filtered-plugin"])],
    );

    let (entries, context) = c.into_manifest_parts();

    assert_eq!(entries.rules.len(), 1);
    assert_eq!(
        entries.rules[0]
            .plugins
            .iter()
            .map(|p| p.as_str())
            .collect::<Vec<_>>(),
        vec!["kept-plugin"],
    );
    assert_eq!(context.rule_owners.len(), 1);
}
