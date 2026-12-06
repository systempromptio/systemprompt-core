use systemprompt_bridge::gateway::manifest::{
    ManifestError, SignedManifestBuilder, SignedManifestEnvelope, bridge_version_is_supported,
    decode_payload,
};
use systemprompt_bridge::gateway::manifest_version::ManifestVersion;
use systemprompt_bridge::ids::ManifestSignature;
use systemprompt_identifiers::{HostId, HostProductId};
use systemprompt_models::bridge::host::{
    ConfigOwner, HookFamily, HostAppKind, HostCatalog, HostDescriptor, HostKind,
};
use systemprompt_models::bridge::manifest::{manifest_min_bridge_version, min_bridge_version};
use systemprompt_test_fixtures::unique_user_id;

fn envelope_requiring(floor: Option<&str>) -> SignedManifestEnvelope {
    let manifest = SignedManifestBuilder::new(
        ManifestVersion::try_new("2026-04-22T00:00:00Z-01abcdef").expect("version"),
        chrono::DateTime::parse_from_rfc3339("2026-04-22T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        chrono::DateTime::parse_from_rfc3339("2026-04-22T00:00:00Z")
            .expect("rfc3339")
            .with_timezone(&chrono::Utc),
        unique_user_id("bridge-floor"),
    )
    .build();
    let mut value = serde_json::to_value(&manifest).expect("serializes");
    value["min_bridge_version"] = floor.map_or(serde_json::Value::Null, |f| f.into());
    SignedManifestEnvelope {
        payload: value.to_string(),
        signature: ManifestSignature::new(""),
        signatures: Vec::new(),
    }
}

#[test]
fn a_floor_above_this_build_is_rejected_with_both_versions_named() {
    let err = decode_payload(&envelope_requiring(Some("999.0.0")))
        .expect_err("a bridge below the floor must not sync");
    match err {
        ManifestError::BridgeTooOld { local, required } => {
            assert_eq!(required, "999.0.0");
            assert!(
                !local.is_empty(),
                "the local version is reported to the user"
            );
        },
        other => panic!("expected BridgeTooOld, got {other:?}"),
    }
}

#[test]
fn a_floor_at_or_below_this_build_is_accepted() {
    decode_payload(&envelope_requiring(Some("0.0.1"))).expect("a supported bridge syncs");
}

#[test]
fn a_gateway_that_declares_no_floor_is_accepted() {
    decode_payload(&envelope_requiring(None)).expect("an older gateway still syncs");
}

#[test]
fn the_floor_comparison_orders_numerically_not_lexically() {
    assert!(
        bridge_version_is_supported("0.1.10", &semver::Version::new(0, 1, 9)),
        "0.1.10 is newer than 0.1.9; a lexical compare would invert this"
    );
    assert!(!bridge_version_is_supported(
        "0.1.9",
        &semver::Version::new(0, 1, 10)
    ));
    assert!(
        bridge_version_is_supported("1.0.0", &semver::Version::new(1, 0, 0)),
        "the floor itself is supported"
    );
}

#[test]
fn an_unparseable_version_is_refused() {
    assert!(
        !bridge_version_is_supported("dev-build", &semver::Version::new(1, 0, 0)),
        "a version that cannot be parsed cannot be shown to meet the floor; every cargo build \
         carries a semver CARGO_PKG_VERSION, so a work tree is never refused by this"
    );
}

fn marketplace_with_source_ref(
    reference: Option<&str>,
) -> systemprompt_models::bridge::manifest::ManifestMarketplace {
    use systemprompt_models::bridge::manifest::{
        ManifestExternalMarketplace, ManifestExternalMarketplaceSource, ManifestMarketplace,
    };
    ManifestMarketplace {
        id: systemprompt_identifiers::MarketplaceId::new("acme"),
        name: "Acme".to_owned(),
        plugin_ids: Vec::new(),
        allow_cross_marketplace_dependencies_on: Vec::new(),
        external_marketplaces: vec![ManifestExternalMarketplace {
            name: "upstream".to_owned(),
            source: ManifestExternalMarketplaceSource {
                source: "github".to_owned(),
                repo: Some("acme/upstream".to_owned()),
                url: None,
                reference: reference.map(str::to_owned),
            },
        }],
        external_plugins: Vec::new(),
        claude_code: None,
        opencode: None,
    }
}

#[test]
fn an_external_marketplace_ref_raises_the_manifest_floor() {
    use systemprompt_models::bridge::manifest::EXTERNAL_MARKETPLACE_REF_MIN_BRIDGE;
    let floor = manifest_min_bridge_version(
        &[
            marketplace_with_source_ref(None),
            marketplace_with_source_ref(Some("b2c-agent-plugins@1.10.0")),
        ],
        &HostCatalog::bridge_hosts(),
        std::iter::empty(),
    );

    assert_eq!(floor, EXTERNAL_MARKETPLACE_REF_MIN_BRIDGE);
    assert_eq!(floor, semver::Version::new(0, 63, 0));
}

#[test]
fn a_manifest_without_a_ref_keeps_the_default_floor() {
    let catalog = HostCatalog::bridge_hosts();
    assert_eq!(
        manifest_min_bridge_version(
            &[marketplace_with_source_ref(None)],
            &catalog,
            std::iter::empty()
        ),
        min_bridge_version()
    );
    assert_eq!(
        manifest_min_bridge_version(&[], &catalog, std::iter::empty()),
        min_bridge_version()
    );
}

fn host_owned_descriptor(id: &str, floor: Option<semver::Version>) -> HostDescriptor {
    HostDescriptor {
        id: HostId::new(id),
        product: HostProductId::new(id),
        app_kind: HostAppKind::CliTool,
        config_owner: ConfigOwner::Host,
        min_bridge_version: floor,
        hook_family: HookFamily::HostOwned,
        skill_layout: systemprompt_models::bridge::host::SkillLayout::Claude,
    }
}

#[test]
fn a_host_that_configures_itself_raises_the_manifest_floor() {
    let catalog = HostCatalog::bridge_hosts()
        .with(host_owned_descriptor(
            "harness",
            Some(semver::Version::new(0, 88, 0)),
        ))
        .expect("harness is not a bridge host");

    for host in HostKind::ALL {
        let floor = manifest_min_bridge_version(&[], &catalog, [&host.id()]);
        assert_eq!(floor, min_bridge_version(), "{host}");
    }
    let harness = HostId::new("harness");
    let floor = manifest_min_bridge_version(&[], &catalog, [&harness]);
    assert_eq!(
        floor,
        semver::Version::new(0, 88, 0),
        "the floor is the first bridge that parses this host"
    );
    assert!(
        !bridge_version_is_supported("0.87.0", &floor),
        "a 0.87 bridge has no such host id and must be told to upgrade"
    );
    assert!(bridge_version_is_supported("0.88.0", &floor));

    let unfloored = HostCatalog::bridge_hosts()
        .with(host_owned_descriptor("harness", None))
        .expect("harness is not a bridge host");
    assert_eq!(
        manifest_min_bridge_version(&[], &unfloored, [&harness]),
        min_bridge_version(),
        "a host that declares no floor leaves the default"
    );
    assert_eq!(
        manifest_min_bridge_version(&[], &catalog, [&HostId::new("not-in-the-catalog")]),
        min_bridge_version(),
        "a host absent from the catalog raises nothing"
    );
}

#[test]
fn this_bridge_meets_the_floor_of_every_bridge_host() {
    use systemprompt_bridge::brand::COMPAT_VERSION;

    for descriptor in HostCatalog::bridge_hosts().iter() {
        if let Some(floor) = &descriptor.min_bridge_version {
            assert!(
                bridge_version_is_supported(COMPAT_VERSION, floor),
                "bridge {COMPAT_VERSION} configures {} but is below its floor {floor}",
                descriptor.id
            );
        }
    }
}

#[test]
fn a_bridge_below_the_floor_is_told_to_upgrade_before_it_reads_a_host_it_cannot_parse() {
    let mut envelope = envelope_requiring(Some("999.0.0"));
    let mut value: serde_json::Value =
        serde_json::from_str(&envelope.payload).expect("payload is json");
    value["enabled_hosts"] = serde_json::json!(["claude-code", "a-host-of-a-later-release"]);
    envelope.payload = value.to_string();
    assert!(matches!(
        decode_payload(&envelope),
        Err(ManifestError::BridgeTooOld { .. })
    ));

    value["min_bridge_version"] = serde_json::Value::Null;
    envelope.payload = value.to_string();
    let manifest = decode_payload(&envelope)
        .expect("without the floor this bridge reads a host id it does not configure");
    assert_eq!(
        manifest.enabled_hosts,
        vec![
            HostId::new("claude-code"),
            HostId::new("a-host-of-a-later-release")
        ]
    );
    assert_eq!(
        manifest.bridge_enabled_hosts(),
        vec![HostKind::ClaudeCode],
        "a host outside the bridge host set is skipped, never configured"
    );
}

#[test]
fn the_raised_floor_refuses_a_062_bridge_and_admits_063() {
    use systemprompt_models::bridge::manifest::EXTERNAL_MARKETPLACE_REF_MIN_BRIDGE;

    assert!(
        !bridge_version_is_supported("0.62.0", &EXTERNAL_MARKETPLACE_REF_MIN_BRIDGE),
        "a 0.62 bridge parses external sources strictly and must be told to upgrade"
    );
    assert!(bridge_version_is_supported(
        "0.63.0",
        &EXTERNAL_MARKETPLACE_REF_MIN_BRIDGE
    ));
}
