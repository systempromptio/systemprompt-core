//! The admitted-feature list the app builds navigation from, and a feature
//! the instance's policy hides, which cannot be constructed.

use systemprompt_mobile::{Feature, FeaturePhase, MobileError};
use systemprompt_models::bridge::manifest::{FeatureRule, PhoneFeature, PhoneMemberPolicy};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::{app, signed_in, signed_in_with};

#[tokio::test]
async fn every_built_feature_is_admitted_under_the_default_policy() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;

    let admission = phone.app.feature_admission().unwrap();

    for feature in [
        Feature::Runs,
        Feature::Approvals,
        Feature::Inbox,
        Feature::Documents,
        Feature::Preferences,
    ] {
        assert!(
            admission.admitted.contains(&feature),
            "{feature:?} is admitted"
        );
    }
    assert!(admission.disabled.is_empty());
    assert_eq!(
        phone.app.runs().unwrap().list().unwrap().state().phase,
        FeaturePhase::Loading
    );
}

#[tokio::test]
async fn a_feature_the_policy_disables_is_listed_disabled_and_refused() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeature::Documents, FeatureRule::Disabled)]).unwrap();
    let instance = ScriptedInstance::builder()
        .member_policy(policy.clone())
        .start()
        .await
        .unwrap();
    let phone = signed_in_with(&instance, policy).await;

    let admission = phone.app.feature_admission().unwrap();

    assert!(!admission.admitted.contains(&Feature::Documents));
    assert_eq!(admission.disabled, vec![Feature::Documents]);
    assert_eq!(
        phone.app.documents().map(|_| ()),
        Err(MobileError::FeatureNotAdmitted {
            feature: Feature::Documents
        })
    );
    assert!(phone.app.runs().is_ok());
}

#[test]
fn no_feature_is_constructed_before_anyone_signs_in() {
    let app = app();

    assert_eq!(app.feature_admission(), Err(MobileError::NotSignedIn));
    assert_eq!(app.runs().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(app.approvals().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(app.inbox().map(|_| ()), Err(MobileError::NotSignedIn));
}
