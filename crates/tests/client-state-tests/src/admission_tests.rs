//! Scenario 20 and the single-feature composition: what is admitted from
//! the compiled features, the member policy and mode availability, and a
//! disabled feature's machine that cannot be constructed.

use systemprompt_harness::client::approvals::Approvals;
use systemprompt_harness::client::core::{NotAdmitted, admit, compiled_features};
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

    let admission = admit(&compiled_features(), &policy, &modes(false));

    assert!(!admission.admits(&PhoneFeatureId::new("runs")));
    assert!(!admission.admits(&PhoneFeatureId::new("approvals")));
    assert!(!admission.admits(&PhoneFeatureId::new("chat")));
    assert!(admission.admits(&PhoneFeatureId::new("inbox")));
}

#[test]
fn a_composition_with_one_feature_admits_only_that_feature() {
    let admission = admit(
        &[PhoneFeatureId::new("runs")],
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

    let admission = admit(&[PhoneFeatureId::new("runs")], &policy, &modes(true));

    assert_eq!(
        admission.missing_required(),
        vec![PhoneFeatureId::new("inbox")]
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
