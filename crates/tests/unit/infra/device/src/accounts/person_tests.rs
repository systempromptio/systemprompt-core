//! The person's UI session beside an account's agent credential: requested
//! with a PKCE challenge on the device-link page, opened from the redeemed
//! `ui_code`, sealed in the account store, renewed and rotated, dropped on a
//! refused refresh and on sign-out, absent when the instance offers no code
//! or the sign-in had no device link, and handed to the host once.

use std::sync::Arc;

use systemprompt_device::accounts::{Accounts, PersonSessions};
use systemprompt_device::client::{CredentialError, Freshness, PersonUiClient};
use systemprompt_device::protocol::ids::AccountId;
use systemprompt_device::secure::MemorySealer;
use systemprompt_device::view::SignInOutcome;
use systemprompt_identifiers::ClientId;

use crate::accounts::support::{
    CODE, FakeBrowser, FakeInstance, PAT, PLAIN_CODE, REFRESH, REFRESH_ROTATED, UI_CLIENT,
    UI_TOKEN, UI_TOKEN_RENEWED, open, store_path,
};

const REDIRECT: &str = "http://127.0.0.1/person-ui/callback";

fn person_ui() -> PersonUiClient {
    PersonUiClient {
        client_id: ClientId::new(UI_CLIENT),
        redirect_uri: REDIRECT.to_owned(),
        scope: "user".to_owned(),
    }
}

struct Signed {
    accounts: Accounts,
    sessions: PersonSessions,
    browser: Arc<FakeBrowser>,
    account: AccountId,
}

async fn code_sign_in(
    instance: &FakeInstance,
    dir: &tempfile::TempDir,
    sealer: Arc<MemorySealer>,
    code: &str,
) -> Signed {
    let browser = Arc::new(FakeBrowser::default());
    let accounts = open(&store_path(dir), sealer, Arc::clone(&browser));
    let sessions = accounts.take_person_sessions(person_ui()).unwrap();
    accounts.open_code_page(&instance.url).await.unwrap();
    let outcome = accounts
        .sign_in_code(&instance.url, code.to_owned(), true)
        .await;
    assert_eq!(outcome, SignInOutcome::SignedIn);
    let account = accounts.active_id().unwrap();
    Signed {
        accounts,
        sessions,
        browser,
        account,
    }
}

#[tokio::test]
async fn the_person_sessions_are_handed_out_once() {
    let dir = tempfile::tempdir().unwrap();
    let accounts = open(
        &store_path(&dir),
        Arc::new(MemorySealer::for_tests()),
        Arc::default(),
    );
    assert!(accounts.take_person_sessions(person_ui()).is_some());
    assert!(accounts.take_person_sessions(person_ui()).is_none());
    assert!(accounts.clone().take_person_sessions(person_ui()).is_none());
}

#[tokio::test]
async fn a_code_sign_in_asks_for_and_opens_the_person_session() {
    let instance = FakeInstance::start().await;
    let dir = tempfile::tempdir().unwrap();
    let signed = code_sign_in(&instance, &dir, Arc::new(MemorySealer::for_tests()), CODE).await;

    let page = signed.browser.opened.lock().unwrap()[0].clone();
    let query: Vec<(String, String)> = page.query_pairs().into_owned().collect();
    let param = |name: &str| {
        query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(param("ui_client_id").as_deref(), Some(UI_CLIENT));
    assert_eq!(param("ui_redirect_uri").as_deref(), Some(REDIRECT));
    assert_eq!(param("ui_scope").as_deref(), Some("user"));
    assert_eq!(param("ui_code_challenge_method").as_deref(), Some("S256"));
    assert_eq!(param("ui_code_challenge").map(|c| c.len()), Some(43));

    assert!(signed.sessions.is_held(&signed.account));
    let credentials = signed.sessions.credentials(&signed.account).unwrap();
    assert_eq!(
        credentials.jwt(Freshness::Any).await.unwrap().expose(),
        UI_TOKEN
    );
    let agent = signed
        .accounts
        .session(&signed.account, Freshness::Any)
        .await
        .unwrap();
    assert_ne!(agent.jwt.expose(), UI_TOKEN);

    let on_disk = std::fs::read_to_string(store_path(&dir)).unwrap();
    assert!(on_disk.contains("\"person\""), "{on_disk}");
    assert!(on_disk.contains(UI_CLIENT));
    assert!(!on_disk.contains(REFRESH));
    assert!(!on_disk.contains(UI_TOKEN));
}

#[tokio::test]
async fn a_renewal_rotates_the_refresh_token_and_a_refused_one_drops_the_session() {
    let instance = FakeInstance::start().await;
    let dir = tempfile::tempdir().unwrap();
    let signed = code_sign_in(&instance, &dir, Arc::new(MemorySealer::for_tests()), CODE).await;
    let credentials = signed.sessions.credentials(&signed.account).unwrap();

    let renewed = credentials.jwt(Freshness::Fresh).await.unwrap();
    assert_eq!(renewed.expose(), UI_TOKEN_RENEWED);
    assert!(signed.sessions.is_held(&signed.account));
    let on_disk = std::fs::read_to_string(store_path(&dir)).unwrap();
    assert!(!on_disk.contains(REFRESH_ROTATED));

    let refused = credentials.jwt(Freshness::Fresh).await.unwrap_err();
    assert!(matches!(refused, CredentialError::Refused), "{refused:?}");
    assert!(!signed.sessions.is_held(&signed.account));
    assert!(signed.sessions.credentials(&signed.account).is_none());
    assert!(signed.accounts.get(&signed.account).unwrap().active);
    let on_disk = std::fs::read_to_string(store_path(&dir)).unwrap();
    assert!(!on_disk.contains("\"person\""), "{on_disk}");
}

#[tokio::test]
async fn a_kept_person_session_is_renewed_after_a_restart() {
    let instance = FakeInstance::start().await;
    let dir = tempfile::tempdir().unwrap();
    let sealer = Arc::new(MemorySealer::for_tests());
    let signed = code_sign_in(&instance, &dir, Arc::clone(&sealer), CODE).await;
    let account = signed.account.clone();
    signed.accounts.shutdown();
    drop(signed);

    let reopened = open(&store_path(&dir), sealer, Arc::default());
    let sessions = reopened.take_person_sessions(person_ui()).unwrap();
    assert!(sessions.is_held(&account));
    let credentials = sessions.credentials(&account).unwrap();
    assert_eq!(
        credentials.jwt(Freshness::Any).await.unwrap().expose(),
        UI_TOKEN_RENEWED
    );
}

#[tokio::test]
async fn signing_out_drops_the_person_session() {
    let instance = FakeInstance::start().await;
    let dir = tempfile::tempdir().unwrap();
    let signed = code_sign_in(&instance, &dir, Arc::new(MemorySealer::for_tests()), CODE).await;

    signed.accounts.sign_out(&signed.account).unwrap();
    assert!(!signed.sessions.is_held(&signed.account));
    let on_disk = std::fs::read_to_string(store_path(&dir)).unwrap();
    assert!(!on_disk.contains("\"person\""), "{on_disk}");
}

#[tokio::test]
async fn an_instance_that_offers_no_ui_code_leaves_the_person_session_absent() {
    let instance = FakeInstance::start().await;
    let dir = tempfile::tempdir().unwrap();
    let signed = code_sign_in(
        &instance,
        &dir,
        Arc::new(MemorySealer::for_tests()),
        PLAIN_CODE,
    )
    .await;

    assert!(!signed.sessions.is_held(&signed.account));
    assert!(signed.sessions.credentials(&signed.account).is_none());
    assert!(signed.accounts.get(&signed.account).unwrap().active);
}

#[tokio::test]
async fn a_token_sign_in_holds_no_person_session() {
    let instance = FakeInstance::start().await;
    let dir = tempfile::tempdir().unwrap();
    let accounts = open(
        &store_path(&dir),
        Arc::new(MemorySealer::for_tests()),
        Arc::default(),
    );
    let sessions = accounts.take_person_sessions(person_ui()).unwrap();

    let outcome = accounts
        .sign_in_pat(&instance.url, PAT.to_owned(), true)
        .await;
    assert_eq!(outcome, SignInOutcome::SignedIn);
    assert!(!sessions.is_held(&accounts.active_id().unwrap()));
}

#[tokio::test]
async fn a_browser_sign_in_opens_the_person_session() {
    let instance = FakeInstance::start().await;
    let dir = tempfile::tempdir().unwrap();
    let browser = Arc::new(FakeBrowser {
        answer_with: Some(CODE),
        ..FakeBrowser::default()
    });
    let accounts = open(
        &store_path(&dir),
        Arc::new(MemorySealer::for_tests()),
        Arc::clone(&browser),
    );
    let sessions = accounts.take_person_sessions(person_ui()).unwrap();

    let outcome = accounts
        .sign_in_browser(&instance.url, true)
        .outcome()
        .await;
    assert_eq!(outcome, SignInOutcome::SignedIn);
    let page = browser.opened.lock().unwrap()[0].clone();
    assert!(page.query_pairs().any(|(key, _)| key == "redirect"));
    assert!(
        page.query_pairs()
            .any(|(key, value)| key == "ui_client_id" && value == UI_CLIENT)
    );
    let account = accounts.active_id().unwrap();
    assert!(sessions.is_held(&account));
    let credentials = sessions.credentials(&account).unwrap();
    assert_eq!(
        credentials.jwt(Freshness::Any).await.unwrap().expose(),
        UI_TOKEN
    );
}
