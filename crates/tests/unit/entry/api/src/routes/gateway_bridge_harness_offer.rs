//! What an instance tells a harness before and at its manifest: the
//! discovery document's `harness` offer (withheld, or served with the
//! extensions it admits), the manifest route's refusal of a harness by name
//! (`require_served`), and the always-present `host_extensions` entry of a
//! harness the user has enabled, empty when the instance admits none.

use systemprompt_api::routes::wellknown::bridge::{discovery_document, harness_offer};
use systemprompt_gateway_entry::http::bridge::error::BridgeError;
use systemprompt_gateway_entry::http::bridge::manifest::hosts;
use systemprompt_identifiers::ExternalAgentId;
use systemprompt_manifest::services::external_agent::{ExternalAgentConfig, ExternalAgentKind};
use systemprompt_manifest::services::gateway::GatewayState;
use systemprompt_manifest::services::{BridgeInstanceSpec, GatewayConfig, ServicesConfig};
use systemprompt_models::bridge::host::HostKind;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::instance::{ExtensionAdmission, HostOffer};

fn extension(id: &str) -> HostExtensionId {
    HostExtensionId::try_new(id).expect("kebab-case extension id")
}

fn harness(enabled: bool, extensions: &[&str]) -> ServicesConfig {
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
        harness_offer(&ServicesConfig::default()),
        HostOffer::Withheld
    );
    assert_eq!(
        harness_offer(&harness(false, &["drive"])),
        HostOffer::Withheld
    );
}

#[test]
fn an_instance_that_serves_the_harness_lists_the_extensions_it_admits() {
    assert_eq!(
        harness_offer(&harness(true, &["drive", "brain"])),
        HostOffer::Served {
            admitted_extensions: vec![extension("drive"), extension("brain")],
        }
    );
    assert_eq!(
        harness_offer(&harness(true, &[])),
        HostOffer::Served {
            admitted_extensions: Vec::new(),
        }
    );
}

#[test]
fn the_discovery_document_carries_the_harness_offer() {
    let withheld =
        discovery_document(&with_bridge_instance(ServicesConfig::default())).expect("configured");
    assert_eq!(withheld.harness, Some(HostOffer::Withheld));
    assert_eq!(
        serde_json::to_value(&withheld).expect("serialise")["harness"],
        serde_json::json!({ "state": "withheld" })
    );

    let served =
        discovery_document(&with_bridge_instance(harness(true, &["drive"]))).expect("configured");
    assert_eq!(
        serde_json::to_value(&served).expect("serialise")["harness"],
        serde_json::json!({ "state": "served", "admitted_extensions": ["drive"] })
    );
    assert_eq!(
        served.harness_extension("drive"),
        ExtensionAdmission::Admitted
    );
    assert_eq!(
        served.harness_extension("brain"),
        ExtensionAdmission::NotAdmitted
    );
}

#[test]
fn require_served_lets_every_caller_but_a_refused_harness_through() {
    let declared = harness(true, &[]).instance_hosts();
    let withheld = ServicesConfig::default().instance_hosts();

    assert!(hosts::require_served(None, &withheld, &[]).is_ok());
    assert!(hosts::require_served(Some(HostKind::ClaudeCode), &withheld, &[]).is_ok());
    assert!(
        hosts::require_served(
            Some(&systemprompt_identifiers::HostId::new("harness")),
            &declared,
            &[&systemprompt_identifiers::HostId::new("harness")]
        )
        .is_ok(),
        "a harness the user has enabled gets its manifest"
    );
    assert!(matches!(
        hosts::require_served(
            Some(&systemprompt_identifiers::HostId::new("harness")),
            &withheld,
            &[]
        ),
        Err(BridgeError::HostWithheld(
            systemprompt_identifiers::HostId::new("harness")
        ))
    ));
    assert!(matches!(
        hosts::require_served(
            Some(&systemprompt_identifiers::HostId::new("harness")),
            &declared,
            &[HostKind::ClaudeCode]
        ),
        Err(BridgeError::HostNotEnabledForUser(
            systemprompt_identifiers::HostId::new("harness")
        ))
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
    assert_eq!(
        hosts::calling_host(&request),
        Some(systemprompt_identifiers::HostId::new("harness"))
    );
}

#[test]
fn an_enabled_harness_always_gets_a_host_extensions_entry() {
    let none_admitted = harness(true, &[]);
    let extensions = hosts::host_extensions_for(
        &none_admitted,
        &[&systemprompt_identifiers::HostId::new("harness")],
    );
    assert_eq!(
        extensions.get(&systemprompt_identifiers::HostId::new("harness")),
        Some(&Vec::new()),
        "an empty entry says the instance admits none, which no entry cannot say"
    );
    assert!(hosts::host_extensions_for(&none_admitted, &[HostKind::ClaudeCode]).is_empty());
}
