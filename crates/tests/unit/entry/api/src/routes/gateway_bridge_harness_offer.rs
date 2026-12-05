//! What an instance tells a host that configures itself, here `harness`,
//! before and at its manifest: the discovery document's `host_offers` entry
//! (withheld, or served with the extensions it admits, and absent for a host
//! the instance never declares), the manifest route's refusal of such a host by
//! name (`require_served`), and the always-present `host_extensions` entry of
//! a host the user has enabled, empty when the instance admits none.

use systemprompt_api::routes::wellknown::bridge::{discovery_document, host_offer};
use systemprompt_gateway_entry::http::bridge::error::BridgeError;
use systemprompt_gateway_entry::http::bridge::manifest::hosts;
use systemprompt_identifiers::{ExternalAgentId, HostId, HostProductId};
use systemprompt_manifest::services::external_agent::{
    ExternalAgentConfig, ExternalAgentKind, HostOwnedDeclaration,
};
use systemprompt_manifest::services::gateway::GatewayState;
use systemprompt_manifest::services::{BridgeInstanceSpec, GatewayConfig, ServicesConfig};
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::instance::{ExtensionAdmission, HostOffer};

fn extension(id: &str) -> HostExtensionId {
    HostExtensionId::try_new(id).expect("kebab-case extension id")
}

fn harness() -> HostId {
    HostId::new("harness")
}

fn declaring_harness(enabled: bool, extensions: &[&str]) -> ServicesConfig {
    let id = ExternalAgentId::try_new("harness").expect("valid id");
    let mut services = ServicesConfig::default();
    services.external_agents.insert(
        id.clone(),
        ExternalAgentConfig {
            id,
            display_name: "Harness".to_owned(),
            kind: ExternalAgentKind::DesktopApp,
            enabled,
            default_enabled: true,
            description: String::new(),
            platforms: Vec::new(),
            docs_url: None,
            desktop_policy: systemprompt_models::bridge::desktop_policy::DesktopPolicy::default(),
            extensions: extensions.iter().map(|ext| extension(ext)).collect(),
            host_owned: Some(HostOwnedDeclaration {
                product: HostProductId::new("harness"),
                min_bridge_version: Some(semver::Version::new(0, 88, 0)),
                skill_layout: systemprompt_models::bridge::host::SkillLayout::Claude,
            }),
        },
    );
    services
}

fn with_bridge_instance(mut services: ServicesConfig) -> ServicesConfig {
    let instance: BridgeInstanceSpec = serde_json::from_value(serde_json::json!({
        "device_link_path": "/bridge-auth/device-link",
        "identity_path": "/api/public/bridge/whoami",
    }))
    .expect("instance spec parses");
    services.gateway = Some(GatewayState::Resolved(GatewayConfig {
        bridge_instance: Some(instance),
        ..GatewayConfig::default()
    }));
    services
}

#[test]
fn an_instance_that_declares_no_harness_withholds_it() {
    assert_eq!(
        host_offer(&ServicesConfig::default(), &harness()),
        HostOffer::Withheld
    );
    assert_eq!(
        host_offer(&declaring_harness(false, &["drive"]), &harness()),
        HostOffer::Withheld
    );
}

#[test]
fn an_instance_that_serves_the_harness_lists_the_extensions_it_admits() {
    assert_eq!(
        host_offer(&declaring_harness(true, &["drive", "brain"]), &harness()),
        HostOffer::Served {
            admitted_extensions: vec![extension("drive"), extension("brain")],
        }
    );
    assert_eq!(
        host_offer(&declaring_harness(true, &[]), &harness()),
        HostOffer::Served {
            admitted_extensions: Vec::new(),
        }
    );
}

#[test]
fn the_discovery_document_names_only_the_hosts_the_instance_declares() {
    let silent =
        discovery_document(&with_bridge_instance(ServicesConfig::default())).expect("configured");
    assert!(silent.host_offers.is_empty());
    assert!(
        serde_json::to_value(&silent)
            .expect("serialise")
            .get("host_offers")
            .is_none(),
        "an instance that declares no such host sends no section"
    );
    assert_eq!(
        silent.host_extension(&harness(), "drive"),
        ExtensionAdmission::Unstated
    );

    let withheld = discovery_document(&with_bridge_instance(declaring_harness(false, &["drive"])))
        .expect("configured");
    assert_eq!(
        withheld.host_offers.get(&harness()),
        Some(&HostOffer::Withheld)
    );
    assert_eq!(
        serde_json::to_value(&withheld).expect("serialise")["host_offers"]["harness"],
        serde_json::json!({ "state": "withheld" })
    );

    let served = discovery_document(&with_bridge_instance(declaring_harness(true, &["drive"])))
        .expect("configured");
    assert_eq!(
        serde_json::to_value(&served).expect("serialise")["host_offers"]["harness"],
        serde_json::json!({ "state": "served", "admitted_extensions": ["drive"] })
    );
    assert_eq!(
        served.host_extension(&harness(), "drive"),
        ExtensionAdmission::Admitted
    );
    assert_eq!(
        served.host_extension(&harness(), "brain"),
        ExtensionAdmission::NotAdmitted
    );
}

#[test]
fn require_served_lets_every_caller_but_a_refused_host_through() {
    let declared = declaring_harness(true, &[]).instance_hosts();
    let withheld = ServicesConfig::default().instance_hosts();
    let claude_code = HostKind::ClaudeCode.id();

    assert!(hosts::require_served(None, &withheld, &[]).is_ok());
    assert!(hosts::require_served(Some(&claude_code), &withheld, &[]).is_ok());
    assert!(
        hosts::require_served(Some(&harness()), &declared, &[harness()]).is_ok(),
        "a harness the user has enabled gets its manifest"
    );
    assert!(matches!(
        hosts::require_served(Some(&harness()), &withheld, &[]),
        Err(BridgeError::HostWithheld(ref host)) if *host == harness()
    ));
    assert!(matches!(
        hosts::require_served(Some(&harness()), &declared, &[claude_code]),
        Err(BridgeError::HostNotEnabledForUser(ref host)) if *host == harness()
    ));
}

#[test]
fn the_calling_host_is_read_from_the_client_header() {
    let mut request = axum::http::HeaderMap::new();
    assert_eq!(hosts::calling_host(&request), None);
    request.insert(
        systemprompt_identifiers::headers::CLIENT_KIND,
        axum::http::HeaderValue::from_static("harness"),
    );
    assert_eq!(hosts::calling_host(&request), Some(harness()));
}

#[test]
fn an_enabled_harness_always_gets_a_host_extensions_entry() {
    let none_admitted = declaring_harness(true, &[]);
    let instance = none_admitted.instance_hosts();
    let extensions = hosts::host_extensions_for(&none_admitted, &instance, &[harness()]);
    assert_eq!(
        extensions.get(&harness()),
        Some(&Vec::new()),
        "an empty entry says the instance admits none, which no entry cannot say"
    );
    assert!(
        hosts::host_extensions_for(&none_admitted, &instance, &[HostKind::ClaudeCode.id()])
            .is_empty()
    );
}
