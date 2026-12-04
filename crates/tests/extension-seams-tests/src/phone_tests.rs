use systemprompt::harness::client::core::{ProductFeature, admit};
use systemprompt_identifiers::PhoneFeatureId;
use systemprompt_models::bridge::manifest::{FeatureRule, PhoneMemberPolicy};
use systemprompt_models::sessions::{
    ClientSurface, ExecutionMode, ModeAvailability, ModeAvailabilityReport, ModeOffer,
};

fn fixture() -> PhoneFeatureId {
    PhoneFeatureId::try_new("fixture").expect("feature id")
}

fn offered() -> ProductFeature {
    ProductFeature {
        id: fixture(),
        requires: None,
    }
}

fn remote_offered() -> ModeAvailabilityReport {
    ModeAvailabilityReport {
        surface: ClientSurface::Phone,
        modes: vec![ModeOffer {
            mode: ExecutionMode::Remote,
            availability: ModeAvailability::Available,
        }],
    }
}

fn policy(rule: Option<FeatureRule>) -> PhoneMemberPolicy {
    PhoneMemberPolicy::try_new(rule.map(|rule| (fixture(), rule))).expect("policy")
}

#[test]
fn a_product_feature_the_instance_requires_is_admitted_when_the_app_offers_it() {
    let admission = admit(
        &[],
        &[offered()],
        &policy(Some(FeatureRule::Required)),
        &remote_offered(),
    );
    assert!(admission.admits(&fixture()));
    assert!(admission.require(&fixture()).is_ok());
    assert!(admission.missing_required().is_empty());
}

#[test]
fn a_product_feature_the_instance_disables_is_refused() {
    let admission = admit(
        &[],
        &[offered()],
        &policy(Some(FeatureRule::Disabled)),
        &remote_offered(),
    );
    assert!(!admission.admits(&fixture()));
    assert!(admission.require(&fixture()).is_err());
    assert_eq!(admission.disabled(), vec![fixture()]);
}

#[test]
fn a_required_product_feature_the_app_does_not_offer_is_reported_missing() {
    let admission = admit(
        &[],
        &[],
        &policy(Some(FeatureRule::Required)),
        &remote_offered(),
    );
    assert!(!admission.admits(&fixture()));
    assert_eq!(admission.missing_required(), vec![fixture()]);
}
