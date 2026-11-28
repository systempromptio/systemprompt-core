//! Scenario 20 and the single-feature composition: what is admitted from
//! the compiled features, the member policy and mode availability, and a
//! disabled feature's machine that cannot be constructed.

use systemprompt_harness::client::approvals::Approvals;
use systemprompt_harness::client::core::{NotAdmitted, admit, compiled_features};
use systemprompt_harness::client::documents::DocumentList;
use systemprompt_models::bridge::manifest::{FeatureRule, PhoneFeature, PhoneMemberPolicy};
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
        PhoneMemberPolicy::try_new([(PhoneFeature::Documents, FeatureRule::Disabled)]).unwrap();
    let instance = ScriptedInstance::builder()
        .member_policy(policy.clone())
        .start()
        .await
        .unwrap();
    let phone = signed_in_with(&instance, policy).await;

    let features = phone.session.state().features.unwrap();

    assert!(!features.admitted.contains(&PhoneFeature::Documents));
    assert_eq!(features.disabled, vec![PhoneFeature::Documents]);
    assert!(features.admitted.contains(&PhoneFeature::Runs));
    assert_eq!(
        DocumentList::new(&phone.context).unwrap_err(),
        NotAdmitted(PhoneFeature::Documents)
    );
}

#[test]
fn a_disabled_runs_hides_approvals_and_an_unavailable_remote_mode_hides_chat() {
    let policy = PhoneMemberPolicy::try_new([(PhoneFeature::Runs, FeatureRule::Disabled)]).unwrap();

    let admission = admit(&compiled_features(), &policy, &modes(false));

    assert!(!admission.admits(PhoneFeature::Runs));
    assert!(!admission.admits(PhoneFeature::Approvals));
    assert!(!admission.admits(PhoneFeature::Chat));
    assert!(!admission.admits(PhoneFeature::Attachments));
    assert!(admission.admits(PhoneFeature::Inbox));
}

#[test]
fn a_composition_with_one_feature_admits_only_that_feature() {
    let admission = admit(
        &[PhoneFeature::Runs],
        &PhoneMemberPolicy::default(),
        &modes(true),
    );

    assert_eq!(admission.features(), vec![PhoneFeature::Runs]);
    assert!(admission.disabled().is_empty());
}

#[test]
fn a_required_feature_the_build_lacks_is_reported() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeature::Inbox, FeatureRule::Required)]).unwrap();

    let admission = admit(&[PhoneFeature::Runs], &policy, &modes(true));

    assert_eq!(admission.missing_required(), vec![PhoneFeature::Inbox]);
}

#[tokio::test]
async fn approvals_cannot_be_built_where_runs_is_disabled() {
    let policy = PhoneMemberPolicy::try_new([(PhoneFeature::Runs, FeatureRule::Disabled)]).unwrap();
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in_with(&instance, policy).await;

    assert_eq!(
        Approvals::new(&phone.context).unwrap_err(),
        NotAdmitted(PhoneFeature::Approvals)
    );
}
