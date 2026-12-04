//! The discovery document's `host_offers` section: the offer's wire shape, a
//! document that names no host, and the admission it states for one
//! extension of one host.

use serde_json::json;
use systemprompt_identifiers::HostId;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::instance::{BridgeDiscovery, ExtensionAdmission, HostOffer};

fn served(ids: &[&str]) -> HostOffer {
    HostOffer::Served {
        admitted_extensions: ids
            .iter()
            .map(|id| HostExtensionId::try_new(*id).expect("kebab-case id"))
            .collect(),
    }
}

fn harness() -> HostId {
    HostId::new("harness")
}

fn document(offer: serde_json::Value) -> BridgeDiscovery {
    let mut value = json!({
        "contract": "1",
        "device_link_path": "/bridge-auth/device-link",
        "identity_path": "/v1/bridge/whoami",
        "branding": {},
        "enabled_hosts": [],
    });
    if !offer.is_null() {
        value["host_offers"] = json!({ "harness": offer });
    }
    serde_json::from_value(value).expect("document parses")
}

#[test]
fn a_host_offer_round_trips_tagged_by_state() {
    assert_eq!(
        serde_json::to_value(HostOffer::Withheld).unwrap(),
        json!({ "state": "withheld" })
    );
    assert_eq!(
        serde_json::to_value(served(&["drive", "brain"])).unwrap(),
        json!({ "state": "served", "admitted_extensions": ["drive", "brain"] })
    );
    for offer in [HostOffer::Withheld, served(&[]), served(&["governance"])] {
        let wire = serde_json::to_string(&offer).unwrap();
        assert_eq!(serde_json::from_str::<HostOffer>(&wire).unwrap(), offer);
    }
}

#[test]
fn a_served_offer_without_a_list_admits_nothing() {
    let offer: HostOffer = serde_json::from_value(json!({ "state": "served" })).unwrap();
    assert_eq!(offer, served(&[]));
    assert_eq!(offer.admission("drive"), ExtensionAdmission::NotAdmitted);
}

#[test]
fn an_unknown_state_is_refused() {
    assert!(serde_json::from_value::<HostOffer>(json!({ "state": "maybe" })).is_err());
}

#[test]
fn extension_admission_is_snake_case_on_the_wire() {
    for (admission, wire) in [
        (ExtensionAdmission::Admitted, "admitted"),
        (ExtensionAdmission::NotAdmitted, "not_admitted"),
        (ExtensionAdmission::Unstated, "unstated"),
    ] {
        assert_eq!(serde_json::to_value(admission).unwrap(), json!(wire));
        assert_eq!(
            serde_json::from_value::<ExtensionAdmission>(json!(wire)).unwrap(),
            admission
        );
    }
}

#[test]
fn admission_names_each_listed_extension_and_refuses_the_rest() {
    let offer = served(&["drive", "brain"]);
    assert_eq!(offer.admission("drive"), ExtensionAdmission::Admitted);
    assert_eq!(offer.admission("brain"), ExtensionAdmission::Admitted);
    assert_eq!(
        offer.admission("governance"),
        ExtensionAdmission::NotAdmitted
    );
    assert_eq!(
        HostOffer::Withheld.admission("drive"),
        ExtensionAdmission::NotAdmitted
    );
}

#[test]
fn a_document_states_each_extension_through_its_host_offer() {
    let silent = document(serde_json::Value::Null);
    assert!(silent.host_offers.is_empty());
    assert_eq!(
        silent.host_extension(&harness(), "drive"),
        ExtensionAdmission::Unstated
    );
    assert!(
        serde_json::to_value(&silent)
            .unwrap()
            .get("host_offers")
            .is_none(),
        "an empty offer map stays absent on the wire"
    );

    let withheld = document(json!({ "state": "withheld" }));
    assert_eq!(
        withheld.host_extension(&harness(), "drive"),
        ExtensionAdmission::NotAdmitted
    );

    let admitted = document(json!({ "state": "served", "admitted_extensions": ["drive"] }));
    assert_eq!(
        admitted.host_extension(&harness(), "drive"),
        ExtensionAdmission::Admitted
    );
    assert_eq!(
        admitted.host_extension(&harness(), "brain"),
        ExtensionAdmission::NotAdmitted
    );
    assert_eq!(
        admitted.host_extension(&HostId::new("other-host"), "drive"),
        ExtensionAdmission::Unstated,
        "a host the section does not name is told nothing"
    );
}
