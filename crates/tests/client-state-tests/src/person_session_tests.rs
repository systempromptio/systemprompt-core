//! The phone's person session through the sign-in machine: a browser sign-in
//! of an app that names its `person_ui` client carries the second PKCE
//! challenge and opens the person's UI session, kept beside the PAT and
//! handed out once; a restore finds it again; a pairing code or an app that
//! names no client opens none; signing out revokes it on the instance and
//! wipes it, and says whether the instance acknowledged the sign-out.

use std::sync::Arc;

use systemprompt_device::client::PersonUiClient;
use systemprompt_harness::client::session::{PersonEnded, Session, SessionAction};
use systemprompt_harness::client::sign_in::{
    CredentialVault, SignIn, SignInAction, SignInPath, SignInSettings, SignInStep, Unmanaged,
};
use systemprompt_identifiers::ClientId;
use systemprompt_models::bridge::gateway::{
    DEVICE_LINK_UI_CLIENT_ID, DEVICE_LINK_UI_CODE_CHALLENGE, DEVICE_LINK_UI_CODE_CHALLENGE_METHOD,
};
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use systemprompt_scripted_instance::ScriptedInstance;
use url::Url;

use crate::fixture::{Fakes, browse, fakes, settings};

const PERSON_CLIENT: &str = "phone-ui";

fn with_person() -> SignInSettings {
    let mut settings = settings(semver::Version::new(1, 0, 0));
    settings.person = Some(PersonUiClient {
        client_id: ClientId::new(PERSON_CLIENT),
        redirect_uri: "io.systemprompt.app:/oauth/person".to_owned(),
        scope: "user".to_owned(),
    });
    settings
}

fn query(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

async fn browser_sign_in(
    instance: &ScriptedInstance,
    settings: SignInSettings,
) -> (Fakes, Url, Session) {
    let fakes = fakes(Arc::new(Unmanaged), None, PhoneMemberPolicy::default());
    let sign_in = SignIn::new(fakes.platform.clone(), settings);
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("expected the browser step");
    };
    let session = sign_in
        .act(SignInAction::BrowserRedirect(browse(&url).await))
        .await
        .expect("signed in");
    (fakes, url, session)
}

#[tokio::test]
async fn a_browser_sign_in_opens_the_person_session_and_hands_it_out_once() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (fakes, url, session) = browser_sign_in(&instance, with_person()).await;

    assert_eq!(
        query(&url, DEVICE_LINK_UI_CLIENT_ID).as_deref(),
        Some(PERSON_CLIENT)
    );
    assert_eq!(
        query(&url, DEVICE_LINK_UI_CODE_CHALLENGE_METHOD).as_deref(),
        Some("S256")
    );
    let person_challenge = query(&url, DEVICE_LINK_UI_CODE_CHALLENGE).unwrap();
    assert_ne!(
        Some(person_challenge),
        query(&url, "code_challenge"),
        "a second PKCE pair"
    );

    let address = session.state().instance.address;
    assert!(
        fakes
            .platform
            .vault
            .open_person(&address)
            .unwrap()
            .is_some()
    );
    let person = session.take_person().expect("the person session");
    assert!(person.is_held());
    assert!(session.take_person().is_none(), "handed out once");
}

#[tokio::test]
async fn signing_out_revokes_the_person_session_and_wipes_it() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (fakes, _url, session) = browser_sign_in(&instance, with_person()).await;
    let person = session.take_person().unwrap();
    let address = session.state().instance.address;

    session.act(SessionAction::SignOut).await;

    let signed_out = session.state().signed_out.expect("signed out");
    assert_eq!(signed_out.person, PersonEnded::Acknowledged);
    assert!(!person.is_held());
    assert!(
        fakes
            .platform
            .vault
            .open_person(&address)
            .unwrap()
            .is_none()
    );
    assert!(fakes.store.is_empty());
}

#[tokio::test]
async fn a_restore_finds_the_kept_person_session() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (fakes, _url, _session) = browser_sign_in(&instance, with_person()).await;
    let again = SignIn::new(fakes.platform.clone(), with_person());
    let restored = again
        .act(SignInAction::Restore(instance.base_url().to_owned()))
        .await
        .expect("restored");
    assert!(
        restored
            .take_person()
            .is_some_and(|person| person.is_held())
    );
}

#[tokio::test]
async fn an_app_that_names_no_person_client_opens_none() {
    let instance = ScriptedInstance::builder().start().await.unwrap();
    let (_fakes, url, session) =
        browser_sign_in(&instance, settings(semver::Version::new(1, 0, 0))).await;
    assert_eq!(query(&url, DEVICE_LINK_UI_CODE_CHALLENGE), None);
    assert!(session.take_person().is_none());
    session.act(SessionAction::SignOut).await;
    let signed_out = session.state().signed_out.expect("signed out");
    assert_eq!(signed_out.person, PersonEnded::NotHeld);
}

#[tokio::test]
async fn a_pairing_code_opens_no_person_session() {
    let instance = ScriptedInstance::builder()
        .pairing_code("PAIR-1234")
        .start()
        .await
        .unwrap();
    let fakes = fakes(Arc::new(Unmanaged), None, PhoneMemberPolicy::default());
    let sign_in = SignIn::new(fakes.platform.clone(), with_person());
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::PairingCode))
        .await;
    let session = sign_in
        .act(SignInAction::PairingCode("PAIR-1234".to_owned()))
        .await
        .expect("signed in");
    assert!(session.take_person().is_none());
    let address = session.state().instance.address;
    assert!(
        fakes
            .platform
            .vault
            .open_person(&address)
            .unwrap()
            .is_none()
    );
}
