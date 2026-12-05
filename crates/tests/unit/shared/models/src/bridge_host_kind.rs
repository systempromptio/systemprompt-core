use std::collections::BTreeMap;

use systemprompt_identifiers::{ExtensionId, HostId, HostProductId};
use systemprompt_models::bridge::host::{
    ConfigOwner, HookFamily, HostAppKind, HostCatalog, HostCatalogError, HostDescriptor, HostKind,
    HostProduct,
};
use systemprompt_models::bridge::manifest::{
    SignedManifest, manifest_min_bridge_version, min_bridge_version,
};
use systemprompt_models::feedback::EvaluatorClient;
use systemprompt_models::mcp::ExecutionSource;
use systemprompt_models::origin::ClientKind;

fn host(id: &str) -> HostId {
    HostId::try_new(id).expect("host id")
}

fn fixture_host() -> HostDescriptor {
    HostDescriptor {
        id: host("fixture-host"),
        product: HostProductId::try_new("fixture").expect("product id"),
        app_kind: HostAppKind::DesktopApp,
        config_owner: ConfigOwner::Host,
        min_bridge_version: Some(semver::Version::new(9, 1, 0)),
        hook_family: HookFamily::HostOwned,
        skill_layout: systemprompt_models::bridge::host::SkillLayout::Claude,
    }
}

#[test]
fn every_bridge_host_round_trips_through_its_wire_id() {
    for kind in HostKind::ALL {
        assert_eq!(kind.as_str().parse::<HostKind>(), Ok(kind));
        assert_eq!(HostKind::from_id(&kind.id()), Some(kind));
        assert_eq!(kind.descriptor().config_owner, ConfigOwner::Bridge);
    }
    assert!("harness".parse::<HostKind>().is_err());
    assert_eq!(HostKind::from_id(&host("fixture-host")), None);
}

#[test]
fn packaging_and_product_split_the_pairs() {
    assert_eq!(HostKind::Codex.kind(), HostAppKind::DesktopApp);
    assert_eq!(HostKind::CodexCli.kind(), HostAppKind::CliTool);
    assert_eq!(HostKind::CodexCli.product(), HostProduct::Codex);
    let codex: Vec<HostKind> = HostProduct::Codex.hosts().collect();
    assert_eq!(codex, [HostKind::Codex, HostKind::CodexCli]);
}

#[test]
fn the_bridge_catalog_holds_the_seven_bridge_hosts() {
    let catalog = HostCatalog::bridge_hosts();
    assert_eq!(catalog.iter().count(), HostKind::ALL.len());
    assert!(
        catalog
            .iter()
            .all(|descriptor| descriptor.config_owner == ConfigOwner::Bridge)
    );
    assert_eq!(
        catalog.shares_config_with(&HostKind::Codex.id()),
        Some(&HostKind::CodexCli.id())
    );
    assert_eq!(catalog.shares_config_with(&HostKind::ClaudeCode.id()), None);
}

#[test]
fn a_composition_adds_a_host_owned_host_once() {
    let catalog = HostCatalog::bridge_hosts()
        .with(fixture_host())
        .expect("a new host is admitted");
    assert_eq!(
        catalog.config_owner(&host("fixture-host")),
        Some(ConfigOwner::Host)
    );
    assert_eq!(
        catalog.with(fixture_host()),
        Err(HostCatalogError::Duplicate(host("fixture-host")))
    );
    assert_eq!(
        HostCatalog::bridge_hosts().with(HostKind::Hermes.descriptor()),
        Err(HostCatalogError::Duplicate(HostKind::Hermes.id()))
    );
}

#[test]
fn a_non_host_client_or_source_word_is_refused_as_a_host_owned_id() {
    for word in [
        "pi", "other", "internal", "unknown", "proxy", "gateway", "cowork",
    ] {
        let descriptor = HostDescriptor {
            id: host(word),
            ..fixture_host()
        };
        assert!(HostCatalog::is_reserved(&host(word)), "{word}");
        assert_eq!(
            HostCatalog::bridge_hosts().with(descriptor),
            Err(HostCatalogError::Reserved(host(word)))
        );
    }
    assert!(!HostCatalog::is_reserved(&host("fixture-host")));
    assert!(!HostCatalog::is_reserved(&HostKind::Hermes.id()));
}

#[test]
fn host_targets_must_name_a_host_the_catalog_declares() {
    let bridge = HostCatalog::bridge_hosts();
    let declared = HostCatalog::bridge_hosts()
        .with(fixture_host())
        .expect("a new host is admitted");

    assert_eq!(bridge.validate_targets(&["claude-code", "cowork"]), Ok(()));
    assert_eq!(
        bridge
            .validate_targets(&["claude-code", "claud-code"])
            .map_err(|unknown| unknown.0),
        Err("claud-code".to_owned())
    );
    assert_eq!(
        bridge
            .validate_targets(&["fixture-host"])
            .map_err(|unknown| unknown.0),
        Err("fixture-host".to_owned())
    );
    assert_eq!(declared.validate_targets(&["fixture-host"]), Ok(()));
    assert_eq!(
        declared
            .validate_targets(&["Not A Host"])
            .map_err(|unknown| unknown.0),
        Err("Not A Host".to_owned())
    );
}

#[test]
fn both_packagings_of_a_product_wear_one_client_kind() {
    assert_eq!(ClientKind::from(HostKind::Codex), ClientKind::Codex);
    assert_eq!(ClientKind::from(HostKind::CodexCli), ClientKind::Codex);
    assert_eq!(
        ClientKind::for_host(&HostKind::ClaudeCode.id()),
        ClientKind::ClaudeCode
    );
    assert_eq!(
        ClientKind::for_host(&host("fixture-host")),
        ClientKind::Host(host("fixture-host"))
    );
}

#[test]
fn a_host_owned_client_kind_round_trips_as_its_bare_id() {
    let kind = ClientKind::Host(host("fixture-host"));
    assert_eq!(serde_json::to_string(&kind).unwrap(), r#""fixture-host""#);
    assert_eq!(ClientKind::parse("fixture-host"), Ok(kind));
    assert_eq!(ClientKind::parse("claude-code"), Ok(ClientKind::ClaudeCode));
    assert!(ClientKind::parse("Not A Host").is_err());
    assert!(!ClientKind::DECLARABLE.contains(&ClientKind::Host(host("fixture-host"))));
}

#[test]
fn evaluator_clients_accept_their_hosts() {
    assert!(EvaluatorClient::Codex.accepts(&HostKind::CodexCli.id()));
    let harness = EvaluatorClient::Host(host("harness"));
    assert!(harness.accepts(&host("harness")));
    assert!(!harness.accepts(&host("fixture-host")));
    assert!(!harness.accepts(&HostKind::ClaudeCode.id()));
    assert_eq!(
        EvaluatorClient::try_from(ClientKind::Host(host("fixture-host"))).ok(),
        Some(EvaluatorClient::Host(host("fixture-host")))
    );
    assert_eq!(EvaluatorClient::for_host(&host("internal")), None);
    assert_eq!(
        EvaluatorClient::for_host(&HostKind::OpenCodeCli.id()),
        Some(EvaluatorClient::OpenCode)
    );
}

#[test]
fn hook_sources_follow_the_hook_family() {
    assert_eq!(
        ExecutionSource::from_hook_host(&HostKind::OpenCodeCli.descriptor()),
        ExecutionSource::HookOpenCode
    );
    assert_eq!(
        ExecutionSource::from_hook_host(&HostKind::CodexCli.descriptor()),
        ExecutionSource::HookClaudeCode
    );
    let owned = ExecutionSource::from_hook_host(&fixture_host());
    assert_eq!(owned.as_str(), "hook_fixture_host");
    assert_eq!(
        ExecutionSource::parse("hook_fixture_host"),
        Some(owned.clone())
    );
    assert_eq!(
        ExecutionSource::parse("hook_harness").map(|s| s.as_str().to_owned()),
        Some("hook_harness".to_owned())
    );
    assert!(!owned.is_server_observed());
    assert_eq!(ExecutionSource::parse("hook_"), None);
}

#[test]
fn a_manifest_naming_a_host_requires_the_first_bridge_that_parses_it() {
    let catalog = HostCatalog::bridge_hosts().with(fixture_host()).unwrap();
    let named = [HostKind::ClaudeCode.id(), host("fixture-host")];
    assert_eq!(
        manifest_min_bridge_version(&[], &catalog, &named),
        semver::Version::new(9, 1, 0)
    );
    let bridge_only = [HostKind::ClaudeCode.id()];
    assert_eq!(
        manifest_min_bridge_version(&[], &catalog, &bridge_only),
        min_bridge_version()
    );
}

fn manifest_json(enabled_hosts: &str, protocols: &str) -> String {
    format!(
        r#"{{
            "min_schema_version": 1,
            "manifest_version": "2026-10-22T00:00:00Z-00000001",
            "issued_at": "2026-10-22T00:00:00Z",
            "not_before": "2026-10-22T00:00:00Z",
            "user_id": "user-1",
            "plugins": [],
            "managed_mcp_servers": [],
            "revocations": [],
            "enabled_hosts": {enabled_hosts},
            "host_model_protocols": {protocols}
        }}"#
    )
}

#[test]
fn a_manifest_naming_a_malformed_host_id_does_not_deserialise() {
    assert!(serde_json::from_str::<SignedManifest>(&manifest_json(r#"["Cursor"]"#, "{}")).is_err());
    let open: SignedManifest = serde_json::from_str(&manifest_json(
        r#"["codex", "fixture-host"]"#,
        r#"{"codex": ["openai"]}"#,
    ))
    .expect("any well-formed host id parses");
    assert_eq!(
        open.enabled_hosts,
        [HostKind::Codex.id(), host("fixture-host")]
    );
    assert_eq!(open.bridge_enabled_hosts(), [HostKind::Codex]);
    let mut expected = BTreeMap::new();
    expected.insert(HostKind::Codex, vec!["openai".to_owned()]);
    assert_eq!(open.bridge_host_model_protocols(), expected);
}

#[test]
fn host_extensions_map_a_host_id_to_its_extension_ids() {
    let mut value: serde_json::Value =
        serde_json::from_str(&manifest_json(r#"["harness"]"#, "{}")).unwrap();
    value["host_extensions"] = serde_json::json!({"harness": ["drive", "brain"]});
    let manifest: SignedManifest = serde_json::from_value(value).expect("parses");
    assert_eq!(
        manifest.host_extensions.get(&host("harness")),
        Some(&vec![extension("drive"), extension("brain")])
    );
    let empty: SignedManifest =
        serde_json::from_str(&manifest_json(r#"["harness"]"#, "{}")).expect("parses");
    let round = serde_json::to_value(&empty).unwrap();
    assert!(round.get("host_extensions").is_none());
}

fn extension(id: &str) -> ExtensionId {
    ExtensionId::try_new_slug(id).expect("kebab-case extension id")
}

#[test]
fn an_extension_id_is_kebab_case() {
    for id in ["drive", "a", "a1", "drive-sync", "a1-2b-c3"] {
        assert_eq!(extension(id).as_str(), id);
        assert_eq!(extension(id).to_string(), id);
    }
    let longest = "a".repeat(ExtensionId::MAX_SLUG_LEN);
    assert!(ExtensionId::try_new_slug(longest.as_str()).is_ok());
    let too_long = "a".repeat(ExtensionId::MAX_SLUG_LEN + 1);
    for id in [
        "",
        "a-",
        "-a",
        "a--b",
        "Drive",
        "9lives",
        "drive_sync",
        "drive sync",
        "../x",
        "a/b",
        "a\u{7}b",
        too_long.as_str(),
    ] {
        assert!(
            ExtensionId::try_new_slug(id).is_err(),
            "{id:?} is not kebab-case"
        );
    }
}

#[test]
fn a_manifest_carrying_a_malformed_extension_id_does_not_deserialise() {
    for id in ["a-", "a--b", "Drive", "", "../x"] {
        let mut value: serde_json::Value =
            serde_json::from_str(&manifest_json(r#"["harness"]"#, "{}")).unwrap();
        value["host_extensions"] = serde_json::json!({"harness": [id]});
        let err = serde_json::from_value::<SignedManifest>(value)
            .expect_err("the reader validates what the loader validated");
        assert!(err.to_string().contains("kebab-case"), "{id:?}: {err}");
    }
}

#[test]
fn no_named_evaluator_client_is_reachable_as_a_host_owned_id() {
    for named in EvaluatorClient::ALL {
        for word in [named.wire_name().to_owned(), named.as_str().to_owned()] {
            assert_eq!(
                EvaluatorClient::parse(&word),
                Some(named.clone()).filter(|c| c.as_str() == word),
                "{word}"
            );
            assert_eq!(
                EvaluatorClient::from_wire(&word),
                Some(named.clone()).filter(|c| c.wire_name() == word),
                "{word}"
            );
            if let Ok(id) = HostId::try_new(word.as_str()) {
                assert_ne!(
                    EvaluatorClient::for_host(&id),
                    Some(EvaluatorClient::Host(id.clone())),
                    "{word}"
                );
                assert!(
                    HostKind::from_id(&id).is_some() || HostCatalog::is_reserved(&id),
                    "{word} is refused as a host-owned declaration"
                );
            }
        }
    }
    assert_eq!(EvaluatorClient::parse("open-code"), None);
    assert!(HostCatalog::is_reserved(&host("open-code")));
}

#[test]
fn a_host_owned_client_round_trips_through_its_wire_string() {
    for id in ["harness", "fixture-host"] {
        let client = EvaluatorClient::Host(host(id));
        let wire = serde_json::to_string(&client).unwrap();
        assert_eq!(wire, format!("\"{id}\""));
        assert_eq!(
            serde_json::from_str::<EvaluatorClient>(&wire).unwrap(),
            client
        );
    }
    for named in EvaluatorClient::ALL {
        let wire = serde_json::to_string(&named).unwrap();
        assert_eq!(
            serde_json::from_str::<EvaluatorClient>(&wire).unwrap(),
            named
        );
    }
}
