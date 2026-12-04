//! Scenario 20 and the single-feature composition: what is admitted from
//! the compiled features, the member policy and mode availability, and a
//! disabled feature's machine that cannot be constructed, and a product
//! feature that stands on the feature it names.

use systemprompt_harness::client::approvals::Approvals;
use systemprompt_harness::client::core::{NotAdmitted, ProductFeature, admit, compiled_features};
use systemprompt_harness::client::documents::DocumentList;
use systemprompt_identifiers::PhoneFeatureId;
use systemprompt_models::bridge::manifest::{FeatureRule, PhoneMemberPolicy};
use systemprompt_models::sessions::{
    ClientSurface, ExecutionMode, ModeAvailability, ModeAvailabilityReport, ModeOffer,
    ModeUnavailable,
};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::signed_in_with;

fn modes(remote: bool) -> ModeAvailabilityReport {
    ModeAvailabilityReport {
        surface: ClientSurface::Phone,
        modes: vec![ModeOffer {
            mode: ExecutionMode::Remote,
            availability: if remote {
                ModeAvailability::Available
            } else {
                ModeAvailability::Unavailable {
                    reason: ModeUnavailable::DisabledByInstance,
                }
            },
        }],
    }
}

#[tokio::test]
async fn scenario_20_a_feature_the_instance_disables_is_gone() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("documents"), FeatureRule::Disabled)])
            .unwrap();
    let instance = ScriptedInstance::builder()
        .member_policy(policy.clone())
        .start()
        .await
        .unwrap();
    let phone = signed_in_with(&instance, policy).await;

    let features = phone.session.state().features.unwrap();

    assert!(
        !features
            .admitted
            .contains(&PhoneFeatureId::new("documents"))
    );
    assert_eq!(features.disabled, vec![PhoneFeatureId::new("documents")]);
    assert!(features.admitted.contains(&PhoneFeatureId::new("runs")));
    assert_eq!(
        DocumentList::new(&phone.context).unwrap_err(),
        NotAdmitted(PhoneFeatureId::new("documents"))
    );
}

#[test]
fn a_disabled_runs_hides_approvals_and_an_unavailable_remote_mode_hides_chat() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("runs"), FeatureRule::Disabled)]).unwrap();

    let admission = admit(&compiled_features(), &[], &policy, &modes(false));

    assert!(!admission.admits(&PhoneFeatureId::new("runs")));
    assert!(!admission.admits(&PhoneFeatureId::new("approvals")));
    assert!(!admission.admits(&PhoneFeatureId::new("chat")));
    assert!(admission.admits(&PhoneFeatureId::new("inbox")));
}

#[test]
fn a_composition_with_one_feature_admits_only_that_feature() {
    let admission = admit(
        &[PhoneFeatureId::new("runs")],
        &[],
        &PhoneMemberPolicy::default(),
        &modes(true),
    );

    assert_eq!(admission.features(), vec![PhoneFeatureId::new("runs")]);
    assert!(admission.disabled().is_empty());
}

#[test]
fn a_required_feature_the_build_lacks_is_reported() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("inbox"), FeatureRule::Required)])
            .unwrap();

    let admission = admit(&[PhoneFeatureId::new("runs")], &[], &policy, &modes(true));

    assert_eq!(
        admission.missing_required(),
        vec![PhoneFeatureId::new("inbox")]
    );
}

fn dictation() -> ProductFeature {
    ProductFeature {
        id: PhoneFeatureId::new("dictation"),
        requires: Some(PhoneFeatureId::new("chat")),
    }
}

fn chat_and_dictation(policy: &PhoneMemberPolicy, remote: bool) -> (bool, bool) {
    let admission = admit(
        &[PhoneFeatureId::new("chat")],
        &[dictation()],
        policy,
        &modes(remote),
    );
    (
        admission.admits(&PhoneFeatureId::new("chat")),
        admission.admits(&PhoneFeatureId::new("dictation")),
    )
}

#[test]
fn a_product_feature_is_shown_only_while_the_feature_it_stands_on_is() {
    let open = PhoneMemberPolicy::default();
    let chat_off =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("chat"), FeatureRule::Disabled)]).unwrap();

    assert_eq!(chat_and_dictation(&open, true), (true, true));
    assert_eq!(chat_and_dictation(&open, false), (false, false));
    assert_eq!(chat_and_dictation(&chat_off, true), (false, false));
}

#[test]
fn a_refused_product_feature_is_listed_as_disabled() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("chat"), FeatureRule::Disabled)]).unwrap();

    let admission = admit(
        &[PhoneFeatureId::new("chat")],
        &[dictation()],
        &policy,
        &modes(true),
    );

    assert_eq!(
        admission.disabled(),
        vec![
            PhoneFeatureId::new("chat"),
            PhoneFeatureId::new("dictation")
        ]
    );
}

#[test]
fn a_product_feature_whose_feature_is_not_built_is_not_shown() {
    let admission = admit(
        &[PhoneFeatureId::new("runs")],
        &[dictation()],
        &PhoneMemberPolicy::default(),
        &modes(true),
    );

    assert!(!admission.admits(&PhoneFeatureId::new("dictation")));
    assert_eq!(admission.disabled(), vec![PhoneFeatureId::new("dictation")]);
}

#[test]
fn a_required_product_feature_the_app_offers_is_not_missing() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("dictation"), FeatureRule::Required)])
            .unwrap();

    let offered = admit(
        &[PhoneFeatureId::new("chat")],
        &[dictation()],
        &policy,
        &modes(true),
    );
    let lacking = admit(&[PhoneFeatureId::new("chat")], &[], &policy, &modes(true));

    assert!(offered.missing_required().is_empty());
    assert!(offered.admits(&PhoneFeatureId::new("dictation")));
    assert_eq!(
        lacking.missing_required(),
        vec![PhoneFeatureId::new("dictation")]
    );
}

#[tokio::test]
async fn approvals_cannot_be_built_where_runs_is_disabled() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("runs"), FeatureRule::Disabled)]).unwrap();
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in_with(&instance, policy).await;

    assert_eq!(
        Approvals::new(&phone.context).unwrap_err(),
        NotAdmitted(PhoneFeatureId::new("approvals"))
    );
}
