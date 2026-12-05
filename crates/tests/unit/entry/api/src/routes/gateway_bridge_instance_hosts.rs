//! `instance_enabled_hosts` gates the host list on the operator's
//! `external_agents` catalog. A host the bridge configures is served unless
//! its entry says `enabled: false`; a host that configures itself (declared
//! with `host_owned`, here `harness`) is served only when its entry says
//! `enabled: true`, and with no entry is withheld from the instance hosts, the
//! per-user manifest and consumer authorization alike. Catalog ids (snake_case)
//! map onto host ids (kebab-case); `default_enabled: false` keeps an enabled
//! host but makes it opt-in. `host_extensions` is additive capability a
//! host-owned host alone may declare, and the manifest route carries it only
//! for a host the user has enabled. A host that configures itself reaches a
//! user only through that user's own enabled row, and a key that names no host
//! is refused.

use std::collections::BTreeMap;
use systemprompt_gateway_entry::http::bridge::manifest::hosts;

use systemprompt_identifiers::{ExternalAgentId, HostId, HostProductId};
use systemprompt_manifest::services::ServicesConfig;
use systemprompt_manifest::services::external_agent::{
    ExternalAgentConfig, ExternalAgentKind, HostOwnedDeclaration,
};
use systemprompt_marketplace_entry::http::managed::consumer::instance_serves;
use systemprompt_models::bridge::host::{ConfigOwner, HostKind, SkillLayout};
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::manifest::{
    bridge_version_is_supported, manifest_min_bridge_version, min_bridge_version,
};
use systemprompt_models::feedback::EvaluatorClient;
use systemprompt_oauth::repository::EnabledHostPrefs;

fn keyed_entry(key: &str, id: &str, enabled: bool) -> (ExternalAgentId, ExternalAgentConfig) {
    (
        ExternalAgentId::try_new(key).expect("valid ExternalAgentId"),
        ExternalAgentConfig {
            id: ExternalAgentId::try_new(id).expect("valid ExternalAgentId"),
            display_name: id.to_owned(),
            kind: ExternalAgentKind::CliTool,
            enabled,
            default_enabled: true,
            description: String::new(),
            platforms: Vec::new(),
            docs_url: None,
            desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
            extensions: Vec::new(),
            host_owned: None,
        },
    )
}

fn harness() -> HostId {
    HostId::new("harness")
}

fn harness_floor() -> semver::Version {
    semver::Version::new(0, 88, 0)
}

fn harness_declaration() -> HostOwnedDeclaration {
    HostOwnedDeclaration {
        product: HostProductId::new("harness"),
        min_bridge_version: Some(harness_floor()),
        skill_layout: SkillLayout::Claude,
    }
}

fn catalog_entry(id: &str, enabled: bool) -> (ExternalAgentId, ExternalAgentConfig) {
    let (key, mut agent) = keyed_entry(id, id, enabled);
    if id == "harness" {
        agent.host_owned = Some(harness_declaration());
    }
    (key, agent)
}

fn bridge_configured() -> Vec<HostId> {
    HostKind::ALL.into_iter().map(HostKind::id).collect()
}

fn bridge_configured_and_harness() -> Vec<HostId> {
    let mut hosts = bridge_configured();
    hosts.push(harness());
    hosts
}

fn declaring(entries: &[(&str, bool)]) -> ServicesConfig {
    let mut services = ServicesConfig::default();
    services.external_agents.extend(
        entries
            .iter()
            .map(|(id, enabled)| catalog_entry(id, *enabled)),
    );
    services
}

#[test]
fn an_empty_catalog_enables_every_bridge_configured_host_and_withholds_harness() {
    let services = ServicesConfig::default();
    assert_eq!(services.instance_enabled_hosts(), bridge_configured());
    assert!(!services.instance_enabled_hosts().contains(&harness()));
    assert!(!services.instance_hosts().enabled.contains(&harness()));
    assert!(services.declared_host_owned().is_empty());
    assert!(!services.host_catalog().contains(&harness()));
}

#[test]
fn a_host_that_configures_itself_is_served_only_when_declared_and_enabled() {
    let enabled = declaring(&[("harness", true)]);
    assert_eq!(
        enabled.instance_enabled_hosts(),
        bridge_configured_and_harness()
    );
    assert_eq!(enabled.declared_host_owned(), vec![harness()]);
    enabled
        .validate()
        .expect("a declared harness entry validates");
    let descriptor = enabled
        .host_catalog()
        .get(&harness())
        .cloned()
        .expect("the declared host is in the catalog");
    assert_eq!(descriptor.config_owner, ConfigOwner::Host);
    assert_eq!(descriptor.min_bridge_version, Some(harness_floor()));

    let disabled = declaring(&[("harness", false)]);
    assert_eq!(disabled.instance_enabled_hosts(), bridge_configured());
    assert_eq!(
        disabled.declared_host_owned(),
        vec![harness()],
        "a disabled host stays declared, so discovery can say it is withheld"
    );

    for host in HostKind::ALL {
        assert!(
            ServicesConfig::default()
                .instance_enabled_hosts()
                .contains(&host.id()),
            "{host}: a bridge-configured host is served with no entry"
        );
    }
}

#[test]
fn a_disabled_catalog_entry_removes_its_host() {
    let services = declaring(&[("codex_cli", false)]);
    assert_eq!(
        services.instance_enabled_hosts(),
        bridge_configured()
            .into_iter()
            .filter(|host| *host != HostKind::CodexCli.id())
            .collect::<Vec<_>>(),
        "disabling the CLI catalog entry leaves the Codex desktop app enabled"
    );
}

#[test]
fn an_enabled_catalog_entry_keeps_its_host() {
    let services = declaring(&[("codex_cli", true), ("claude_desktop", true)]);
    assert_eq!(services.instance_enabled_hosts(), bridge_configured());
}

#[test]
fn snake_case_catalog_ids_map_onto_kebab_case_host_ids() {
    let services = declaring(&[("claude_desktop", false), ("claude_code", false)]);
    assert_eq!(
        services.instance_enabled_hosts(),
        vec![
            HostKind::Codex.id(),
            HostKind::CodexCli.id(),
            HostKind::OpenCode.id(),
            HostKind::OpenCodeCli.id(),
            HostKind::Hermes.id(),
        ]
    );
}

#[test]
fn a_default_off_catalog_entry_is_enabled_but_opt_in() {
    let mut services = ServicesConfig::default();
    let (id, mut agent) = catalog_entry("claude_code", true);
    agent.default_enabled = false;
    services
        .external_agents
        .extend([(id, agent), catalog_entry("hermes", false)]);

    let instance = services.instance_hosts();
    assert!(instance.enabled.contains(&HostKind::ClaudeCode.id()));
    assert!(instance.is_opt_in(&HostKind::ClaudeCode.id()));
    assert!(!instance.enabled.contains(&HostKind::Hermes.id()));
    assert!(
        !instance.is_opt_in(&HostKind::Hermes.id()),
        "a disabled host is not offered at all"
    );
    assert!(
        instance
            .by_default()
            .all(|host| *host != HostKind::ClaudeCode.id())
    );
}

#[test]
fn a_catalog_entry_without_default_enabled_reaches_every_user() {
    let file: ExternalAgentConfig = serde_json::from_value(serde_json::json!({
        "id": "claude_code",
        "display_name": "Claude Code",
        "kind": "cli_tool",
        "enabled": true
    }))
    .expect("parses");
    assert!(file.default_enabled);
}

#[test]
fn the_per_user_manifest_names_harness_only_on_an_instance_that_declares_it() {
    let no_rows = EnabledHostPrefs::default();

    let default_instance = ServicesConfig::default().instance_hosts();
    let hosts_by_default = hosts::user_enabled_hosts(&no_rows, &default_instance);
    assert_eq!(hosts_by_default, bridge_configured());
    assert_eq!(
        manifest_min_bridge_version(&[], &default_instance.catalog, &hosts_by_default),
        min_bridge_version(),
        "a default instance asks nothing new of a deployed bridge"
    );

    let declared = declaring(&[("harness", true)]);
    let declared_instance = declared.instance_hosts();
    assert_eq!(
        hosts::user_enabled_hosts(&no_rows, &declared_instance),
        bridge_configured(),
        "declaring harness changes nothing for a user who has not turned it on"
    );

    let turned_on = EnabledHostPrefs {
        hosts: vec![harness()],
        unknown_enabled_row: false,
    };
    assert_eq!(
        hosts::user_enabled_hosts(&turned_on, &ServicesConfig::default().instance_hosts()),
        bridge_configured(),
        "a stored harness row names nothing on an instance that withholds the host"
    );
    let enabled_hosts = hosts::user_enabled_hosts(&turned_on, &declared_instance);
    assert_eq!(
        enabled_hosts,
        bridge_configured_and_harness(),
        "turning harness on adds it and switches no bridge host off"
    );
    let protocols = hosts::host_model_protocols_for(Vec::new(), &declared_instance);
    let extensions = hosts::host_extensions_for(&declared, &declared_instance, &enabled_hosts);
    let floor = manifest_min_bridge_version(
        &[],
        &declared_instance.catalog,
        hosts::named(&enabled_hosts, &protocols, &extensions),
    );
    assert_eq!(floor, harness_floor());
    assert!(
        !bridge_version_is_supported("0.87.0", &floor),
        "a bridge that cannot parse the host id gets the upgrade-required refusal"
    );
    assert!(bridge_version_is_supported("0.88.0", &floor));
}

#[test]
fn a_user_who_chose_other_hosts_gets_no_harness_and_no_raised_floor() {
    let declared = declaring(&[("harness", true)]);
    let instance = declared.instance_hosts();
    let chose_one = EnabledHostPrefs {
        hosts: vec![HostKind::ClaudeCode.id()],
        unknown_enabled_row: false,
    };
    let enabled_hosts = hosts::user_enabled_hosts(&chose_one, &instance);
    assert_eq!(enabled_hosts, [HostKind::ClaudeCode.id()]);
    let extensions = hosts::host_extensions_for(&declared, &instance, &enabled_hosts);
    assert_eq!(
        manifest_min_bridge_version(
            &[],
            &instance.catalog,
            hosts::named(&enabled_hosts, &BTreeMap::new(), &extensions)
        ),
        min_bridge_version()
    );
}

#[test]
fn a_stored_model_filter_for_a_withheld_host_stays_out_of_the_manifest() {
    let rows = vec![
        (HostKind::Codex.id(), vec!["openai".to_owned()]),
        (harness(), vec!["claude".to_owned()]),
    ];
    let default_instance = ServicesConfig::default().instance_hosts();
    let carried = hosts::host_model_protocols_for(rows.clone(), &default_instance);
    assert_eq!(
        carried.keys().cloned().collect::<Vec<_>>(),
        [HostKind::Codex.id()],
        "a stale row never names a host an older bridge cannot parse"
    );

    let declared = declaring(&[("harness", true)]).instance_hosts();
    let carried = hosts::host_model_protocols_for(rows, &declared);
    assert_eq!(
        carried.keys().cloned().collect::<Vec<_>>(),
        [HostKind::Codex.id(), harness()]
    );
    assert_eq!(
        manifest_min_bridge_version(
            &[],
            &declared.catalog,
            hosts::named(&[], &carried, &BTreeMap::new())
        ),
        harness_floor(),
        "a host named only by a filter key still raises the floor"
    );
}

#[test]
fn a_host_named_only_by_an_extension_key_still_raises_the_floor() {
    let extensions: BTreeMap<HostId, Vec<HostExtensionId>> =
        [(harness(), vec![extension("drive")])]
            .into_iter()
            .collect();
    let catalog = declaring(&[("harness", true)]).host_catalog();
    assert_eq!(
        manifest_min_bridge_version(
            &[],
            &catalog,
            hosts::named(&[HostKind::ClaudeCode.id()], &BTreeMap::new(), &extensions)
        ),
        harness_floor()
    );
}

#[test]
fn consumer_authorization_for_harness_follows_the_instance_declaration() {
    assert!(
        !instance_serves(
            &ServicesConfig::default(),
            &EvaluatorClient::Host(harness())
        ),
        "host=harness is refused on an instance that declares nothing"
    );
    assert!(!instance_serves(
        &declaring(&[("harness", false)]),
        &EvaluatorClient::Host(harness())
    ));
    assert!(
        instance_serves(
            &declaring(&[("harness", true)]),
            &EvaluatorClient::Host(harness())
        ),
        "host=harness is admitted once the instance enables it"
    );
    assert!(instance_serves(
        &ServicesConfig::default(),
        &EvaluatorClient::ClaudeCode
    ));
    assert!(
        !instance_serves(
            &declaring(&[("claude_code", false)]),
            &EvaluatorClient::ClaudeCode
        ),
        "a bridge-configured host the instance switched off is refused too"
    );
}

fn extension(id: &str) -> HostExtensionId {
    HostExtensionId::try_new(id).expect("kebab-case extension id")
}

fn with_extensions(id: &str, extensions: &[&str]) -> (ExternalAgentId, ExternalAgentConfig) {
    let (key, mut agent) = catalog_entry(id, true);
    agent.extensions = extensions.iter().map(|ext| extension(ext)).collect();
    (key, agent)
}

#[test]
fn host_extensions_follow_the_catalog_entry_of_each_enabled_host() {
    let mut services = ServicesConfig::default();
    assert!(services.instance_host_extensions().is_empty());
    services.external_agents.extend([
        with_extensions("harness", &["drive", "brain", "canvas"]),
        with_extensions("codex_cli", &[]),
    ]);
    let extensions = services.instance_host_extensions();
    assert_eq!(
        extensions.keys().cloned().collect::<Vec<_>>(),
        [harness()],
        "a host with no extensions is absent, not an empty list"
    );
    assert_eq!(
        extensions[&harness()],
        [extension("drive"), extension("brain"), extension("canvas")]
    );
    services
        .validate()
        .expect("well-formed extension ids validate");
}

#[test]
fn a_disabled_host_carries_no_extensions() {
    let mut services = ServicesConfig::default();
    let (key, mut agent) = with_extensions("harness", &["drive"]);
    agent.enabled = false;
    services.external_agents.insert(key, agent);
    assert!(services.instance_host_extensions().is_empty());
}

#[test]
fn the_manifest_carries_extensions_only_for_a_host_the_user_has_enabled() {
    let mut services = ServicesConfig::default();
    services
        .external_agents
        .extend([with_extensions("harness", &["drive", "brain"])]);

    let instance = services.instance_hosts();
    let everything =
        hosts::host_extensions_for(&services, &instance, &bridge_configured_and_harness());
    assert_eq!(
        everything.get(&harness()),
        Some(&vec![extension("drive"), extension("brain")])
    );

    let without_harness = hosts::host_extensions_for(&services, &instance, &bridge_configured());
    assert!(
        without_harness.is_empty(),
        "absent means off: a user without the host is told of no extension"
    );
    assert!(hosts::host_extensions_for(&services, &instance, &[]).is_empty());
}

#[test]
fn only_a_host_that_configures_itself_may_declare_extensions() {
    for id in ["codex_cli", "claude_desktop", "hermes"] {
        let mut services = ServicesConfig::default();
        services
            .external_agents
            .extend([with_extensions(id, &["drive"])]);
        let err = services
            .validate()
            .expect_err("extensions on a host the bridge configures mean nothing");
        assert!(
            err.to_string()
                .contains("names a host the bridge configures"),
            "{id}: {err}"
        );
        assert!(
            services.instance_host_extensions().is_empty(),
            "{id}: an unvalidated tree still projects no extension for it"
        );
    }
}

#[test]
fn a_catalog_key_that_names_no_host_fails_validation() {
    for key in ["cursor", "harnes", "codex_cl", "claude_code_cli"] {
        for enabled in [true, false] {
            let services = declaring(&[(key, enabled)]);
            let err = services
                .validate()
                .expect_err("an entry nothing reads must not validate");
            let message = err.to_string();
            assert!(
                message.contains(&format!("key '{key}' names no host")),
                "{message}"
            );
            assert!(message.contains("claude_code"), "{message}");
            assert!(message.contains("host_owned"), "{message}");
        }
    }

    let mistyped_off = declaring(&[("codex_cl", false)]);
    assert!(
        mistyped_off
            .instance_enabled_hosts()
            .contains(&HostKind::CodexCli.id()),
        "the host the operator meant to switch off is still served, which is why the tree is \
         refused"
    );

    let mut unknown_key = ServicesConfig::default();
    unknown_key
        .external_agents
        .extend([with_extensions("cursor", &["drive"])]);
    let err = unknown_key
        .validate()
        .expect_err("the key is refused before its extensions are read");
    assert!(err.to_string().contains("names no host"), "{err}");
}

#[test]
fn a_repeated_extension_fails_validation() {
    let mut services = ServicesConfig::default();
    services
        .external_agents
        .extend([with_extensions("harness", &["drive", "drive"])]);
    let err = services
        .validate()
        .expect_err("a repeated extension must not validate");
    assert!(err.to_string().contains("listed twice"), "{err}");
}

#[test]
fn a_malformed_extension_id_is_refused_when_the_catalog_is_loaded() {
    for id in ["Drive", "", "9lives", "a-", "a--b", "-a"] {
        let err = serde_json::from_value::<ExternalAgentConfig>(serde_json::json!({
            "id": "harness",
            "display_name": "Harness",
            "kind": "desktop_app",
            "enabled": true,
            "extensions": [id]
        }))
        .expect_err("a malformed extension id must not load");
        assert!(err.to_string().contains("kebab-case"), "{id:?}: {err}");
    }
    let loaded: ExternalAgentConfig = serde_json::from_value(serde_json::json!({
        "id": "harness",
        "display_name": "Harness",
        "kind": "desktop_app",
        "enabled": true,
        "extensions": ["drive", "drive-sync"]
    }))
    .expect("kebab-case ids load");
    assert_eq!(
        loaded.extensions,
        [extension("drive"), extension("drive-sync")]
    );
}

#[test]
fn two_catalog_keys_naming_one_host_fail_validation() {
    let mut services = ServicesConfig::default();
    services.external_agents.extend([
        catalog_entry("codex_cli", true),
        catalog_entry("codex-cli", false),
    ]);
    let err = services
        .validate()
        .expect_err("which entry supplies `enabled` would follow map order");
    let message = err.to_string();
    assert!(
        message.contains("both name the host 'codex-cli'"),
        "{message}"
    );
    assert!(message.contains("codex_cli"), "{message}");
}

#[test]
fn a_catalog_key_that_differs_from_its_entry_id_fails_validation() {
    let mut services = ServicesConfig::default();
    services
        .external_agents
        .extend([keyed_entry("codex_cli", "claude_code", true)]);
    let err = services
        .validate()
        .expect_err("the key and the id of an entry must agree");
    assert!(
        err.to_string()
            .contains("id 'claude_code' differs from its key 'codex_cli'"),
        "{err}"
    );

    let mut agreeing = ServicesConfig::default();
    agreeing.external_agents.extend([
        catalog_entry("codex_cli", true),
        catalog_entry("claude_desktop", true),
        catalog_entry("harness", true),
    ]);
    agreeing.validate().expect("agreeing keys and ids validate");
}

#[test]
fn a_bridge_configured_host_cannot_be_declared_host_owned() {
    let mut services = ServicesConfig::default();
    let (key, mut agent) = catalog_entry("codex_cli", true);
    agent.host_owned = Some(harness_declaration());
    services.external_agents.insert(key, agent);
    let err = services
        .validate()
        .expect_err("a host the bridge configures is not host_owned");
    assert!(
        err.to_string().contains("cannot be declared host_owned"),
        "{err}"
    );
}
