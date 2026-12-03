//! First run of a desktop harness: an instance that serves no harness host is
//! named at discovery, before any credential is asked for; an account the
//! instance has not enabled for the harness is named when its manifest is
//! refused; a phone on either instance signs in as before.

use std::sync::Arc;

use systemprompt_harness::client::core::Phase;
use systemprompt_harness::client::session::{SessionAction, SignOutReason, SyncState, SyncStop};
use systemprompt_harness::client::sign_in::{
    SignIn, SignInAction, SignInFault, SignInPath, SignInSettings, SignInStep, Unmanaged,
};
use systemprompt_models::bridge::instance::HarnessOffer;
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use systemprompt_models::devices::DevicePlatform;
use systemprompt_scripted_instance::{HarnessScript, Route, ScriptedInstance};

use crate::fixture::{browse, fakes, requests_on, settings, until};

fn desktop() -> SignInSettings {
    let mut desktop = settings(semver::Version::new(1, 0, 0));
    desktop.app.platform = DevicePlatform::Linux;
    desktop
}

fn manifest_requests(instance: &ScriptedInstance) -> usize {
    requests_on(instance, Route::Manifest).len()
}

#[tokio::test]
async fn a_withheld_harness_is_named_at_discovery() {
    let instance = ScriptedInstance::builder()
        .harness(HarnessScript::withheld())
        .start()
        .await
        .unwrap();
    let fakes = fakes(Arc::new(Unmanaged), None, PhoneMemberPolicy::default());
    let sign_in = SignIn::new(fakes.platform.clone(), desktop());

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;

    let state = sign_in.state();
    assert_eq!(state.phase, Phase::Error(SignInFault::HarnessHostWithheld));
    assert!(
        !matches!(state.step, SignInStep::Options { .. }),
        "no sign-in path is offered"
    );
    let facts = state.instance.expect("the instance is named");
    assert_eq!(facts.harness, Some(HarnessOffer::Withheld));
    assert!(fakes.store.is_empty(), "no credential was asked for");
}

#[tokio::test]
async fn a_phone_signs_in_to_an_instance_that_withholds_the_harness() {
    let instance = ScriptedInstance::builder()
        .harness(HarnessScript::withheld())
        .start()
        .await
        .unwrap();
    let fakes = fakes(Arc::new(Unmanaged), None, PhoneMemberPolicy::default());
    let sign_in = SignIn::new(
        fakes.platform.clone(),
        settings(semver::Version::new(1, 0, 0)),
    );

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;

    assert!(matches!(sign_in.state().step, SignInStep::Options { .. }));
    assert_eq!(sign_in.state().phase, Phase::Content);
}

#[tokio::test]
async fn an_account_not_enabled_for_the_harness_is_named_at_its_manifest() {
    let instance = ScriptedInstance::builder()
        .harness(HarnessScript::default().not_enabled_for_user())
        .start()
        .await
        .unwrap();
    let fakes = fakes(Arc::new(Unmanaged), None, PhoneMemberPolicy::default());
    let sign_in = SignIn::new(fakes.platform.clone(), desktop());

    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("no browser step: {:?}", sign_in.state());
    };
    let session = sign_in
        .act(SignInAction::BrowserRedirect(browse(&url).await))
        .await
        .expect("the credential is accepted");
    session.act(SessionAction::AcceptKey).await;

    let ended = until(session.cell(), |state| state.signed_out.is_some()).await;
    assert_eq!(ended.sync, SyncState::Stopped(SyncStop::SignedOut));
    assert!(session.context().is_none(), "no manifest was applied");
    let refused = until(sign_in.cell(), |state| state.signed_out.is_some()).await;
    assert_eq!(
        refused.phase,
        Phase::Error(SignInFault::HarnessNotEnabledForUser)
    );
    assert_eq!(refused.signed_out, Some(SignOutReason::CredentialRefused));
    assert!(matches!(refused.step, SignInStep::Options { .. }));
    assert!(fakes.store.is_empty(), "the useless credential is not kept");
    assert_eq!(manifest_requests(&instance), 1);
}
