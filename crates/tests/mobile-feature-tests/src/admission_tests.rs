//! The admitted-feature list the app builds navigation from, and a feature
//! the instance's policy hides, which cannot be constructed.

use systemprompt_identifiers::PhoneFeatureId;
use systemprompt_mobile::{FeaturePhase, MobileError};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::bridge::manifest::{FeatureRule, PhoneMemberPolicy};
use systemprompt_scripted_instance::ScriptedInstance;

use crate::fixture::{AGENT, app, signed_in};

#[tokio::test]
async fn every_built_feature_is_admitted_under_the_default_policy() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let phone = signed_in(&instance).await;

    let admission = phone.app.feature_admission().unwrap();

    for name in ["runs", "approvals", "inbox", "documents", "preferences"] {
        let feature = PhoneFeatureId::new(name);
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
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("documents"), FeatureRule::Disabled)])
            .unwrap();
    let instance = ScriptedInstance::builder()
        .member_policy(policy)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;

    let admission = phone.app.feature_admission().unwrap();

    assert!(
        !admission
            .admitted
            .contains(&PhoneFeatureId::new("documents"))
    );
    assert_eq!(admission.disabled, vec![PhoneFeatureId::new("documents")]);
    assert_eq!(
        phone.app.documents().map(|_| ()),
        Err(MobileError::FeatureNotAdmitted {
            feature: PhoneFeatureId::new("documents")
        })
    );
    assert!(phone.app.runs().is_ok());
}

#[tokio::test]
async fn the_agent_directory_lists_the_registry_where_chat_is_disabled() {
    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("chat"), FeatureRule::Disabled)]).unwrap();
    let card = AgentCard::builder(
        AGENT.to_owned(),
        "An agent".to_owned(),
        "http://127.0.0.1/agent".to_owned(),
        "1.0.0".to_owned(),
    )
    .build();
    let instance = ScriptedInstance::builder()
        .agent(card)
        .member_policy(policy)
        .start()
        .await
        .unwrap();
    let phone = signed_in(&instance).await;
    let agents = phone.app.agents().unwrap();

    agents.refresh().await.unwrap();

    let listed = agents.state();
    assert_eq!(listed.phase, FeaturePhase::Content);
    assert_eq!(listed.agents.len(), 1);
    assert_eq!(listed.agents[0].name, AGENT);
    assert_eq!(
        phone.app.chat().map(|_| ()),
        Err(MobileError::FeatureNotAdmitted {
            feature: PhoneFeatureId::new("chat")
        })
    );
}

#[test]
fn no_feature_is_constructed_before_anyone_signs_in() {
    let app = app();

    assert_eq!(app.agents().map(|_| ()), Err(MobileError::NotSignedIn));

    assert_eq!(app.feature_admission(), Err(MobileError::NotSignedIn));
    assert_eq!(app.runs().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(app.approvals().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(app.inbox().map(|_| ()), Err(MobileError::NotSignedIn));
}
