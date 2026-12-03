//! The discovery document's `harness` section: its wire shape, a document
//! from an instance older than the section, and the admission it states for
//! one extension.

use serde_json::json;
use systemprompt_models::bridge::ids::HostExtensionId;
use systemprompt_models::bridge::instance::{BridgeDiscovery, ExtensionAdmission, HarnessOffer};

fn served(ids: &[&str]) -> HarnessOffer {
    HarnessOffer::Served {
        admitted_extensions: ids
            .iter()
            .map(|id| HostExtensionId::try_new(*id).expect("kebab-case id"))
            .collect(),
    }
}

fn document(harness: serde_json::Value) -> BridgeDiscovery {
    let mut value = json!({
        "contract": "1",
        "device_link_path": "/bridge-auth/device-link",
        "identity_path": "/v1/bridge/whoami",
        "branding": {},
        "enabled_hosts": [],
    });
    if !harness.is_null() {
        value["harness"] = harness;
    }
    serde_json::from_value(value).expect("document parses")
}

#[test]
fn a_harness_offer_round_trips_tagged_by_state() {
    assert_eq!(
        serde_json::to_value(HarnessOffer::Withheld).unwrap(),
        json!({ "state": "withheld" })
    );
    assert_eq!(
        serde_json::to_value(served(&["drive", "brain"])).unwrap(),
        json!({ "state": "served", "admitted_extensions": ["drive", "brain"] })
    );
    for offer in [HarnessOffer::Withheld, served(&[]), served(&["governance"])] {
        let wire = serde_json::to_string(&offer).unwrap();
        assert_eq!(serde_json::from_str::<HarnessOffer>(&wire).unwrap(), offer);
    }
}

#[test]
fn a_served_offer_without_a_list_admits_nothing() {
    let offer: HarnessOffer = serde_json::from_value(json!({ "state": "served" })).unwrap();
    assert_eq!(offer, served(&[]));
    assert_eq!(offer.admission("drive"), ExtensionAdmission::NotAdmitted);
}

#[test]
fn an_unknown_state_is_refused() {
    assert!(serde_json::from_value::<HarnessOffer>(json!({ "state": "maybe" })).is_err());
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
        HarnessOffer::Withheld.admission("drive"),
        ExtensionAdmission::NotAdmitted
    );
}

#[test]
fn a_document_states_each_extension_through_its_offer() {
    let older = document(serde_json::Value::Null);
    assert_eq!(older.harness, None);
    assert_eq!(
        older.harness_extension("drive"),
        ExtensionAdmission::Unstated
    );
    assert!(
        serde_json::to_value(&older)
            .unwrap()
            .get("harness")
            .is_none(),
        "an absent offer stays absent on the wire"
    );

    let withheld = document(json!({ "state": "withheld" }));
    assert_eq!(
        withheld.harness_extension("drive"),
        ExtensionAdmission::NotAdmitted
    );

    let admitted = document(json!({ "state": "served", "admitted_extensions": ["drive"] }));
    assert_eq!(
        admitted.harness_extension("drive"),
        ExtensionAdmission::Admitted
    );
    assert_eq!(
        admitted.harness_extension("brain"),
        ExtensionAdmission::NotAdmitted
    );
}
