//! The managed configuration: a default instance, a lock to it, and a
//! pinned manifest key seeded before discovery, against the in-process
//! scripted instance.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_mobile::{
    App, AppFacts, BrowserLauncher, KeyTrust, ManagedConfig, ManagedConfigFault, MobileError,
    MobilePlatform, SignIn, SignInOptions, SignInPath, SyncState, SyncStop,
};
use systemprompt_models::ApiPaths;
use systemprompt_scripted_instance::ScriptedInstance;

const REDIRECT: &str = "http://127.0.0.1:47123/callback";
const FOREIGN_KEY: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

#[derive(Debug, Default)]
struct Opened(Mutex<Vec<String>>);

impl Opened {
    fn last(&self) -> Option<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
    }
}

impl BrowserLauncher for Opened {
    fn open(&self, url: String) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(url);
    }
}

fn app() -> Arc<App> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let data: PathBuf = std::env::temp_dir().join(format!(
        "systemprompt-mobile-managed-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    App::with_data_dir(
        AppFacts {
            app_id: "io.example.app".to_owned(),
            app_version: "1.0.0".to_owned(),
            platform: MobilePlatform::Android,
            os_version: "14".to_owned(),
            product_features: Vec::new(),
            host: systemprompt_identifiers::HostId::new("fixture-host"),
            cleartext: systemprompt_mobile::CleartextPolicy {
                build: systemprompt_mobile::AppBuild::Debug,
                debug_hosts: Vec::new(),
            },
        },
        &data,
    )
    .expect("an app")
}

fn managed(
    default_instance: Option<&str>,
    pinned_manifest_key: Option<&str>,
    other_instances_allowed: bool,
) -> SignInOptions {
    SignInOptions {
        redirect: REDIRECT.to_owned(),
        device_name: Some("phone-1".to_owned()),
        managed: Some(ManagedConfig {
            default_instance: default_instance.map(str::to_owned),
            pinned_manifest_key: pinned_manifest_key.map(str::to_owned),
            other_instances_allowed,
        }),
        person: None,
    }
}

fn refusal(app: &App, options: SignInOptions) -> MobileError {
    app.sign_in(options, Arc::new(Opened::default()))
        .expect_err("the configuration is refused")
}

async fn served_key(instance: &ScriptedInstance) -> String {
    let body: serde_json::Value = reqwest::get(format!(
        "{}{}",
        instance.base_url().trim_end_matches('/'),
        ApiPaths::BRIDGE_PUBKEY
    ))
    .await
    .expect("the key is served")
    .json()
    .await
    .expect("a key document");
    body["pubkey"].as_str().expect("a key").to_owned()
}

async fn signed_in(app: &App, sign_in: &SignIn, browser: &Opened, address: &str) {
    sign_in
        .enter_address(address.to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::Browser)
        .await
        .expect("chosen");
    let url = browser.last().expect("the browser sheet was opened");
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("a client")
        .get(url)
        .send()
        .await
        .expect("the device-link page answers");
    let redirect = response.headers()["location"]
        .to_str()
        .expect("a location")
        .to_owned();
    sign_in
        .browser_redirect(redirect)
        .await
        .expect("redirected");
    assert!(app.session().is_ok(), "signed in");
}

#[test]
fn a_lock_without_an_instance_is_refused() {
    let refused = refusal(&app(), managed(None, None, false));

    assert_eq!(
        refused,
        MobileError::ManagedConfigurationInvalid {
            fault: ManagedConfigFault::LockWithoutInstance
        }
    );
}

#[test]
fn a_key_without_an_instance_is_refused() {
    let refused = refusal(&app(), managed(None, Some(FOREIGN_KEY), true));

    assert_eq!(
        refused,
        MobileError::ManagedConfigurationInvalid {
            fault: ManagedConfigFault::KeyWithoutInstance
        }
    );
}

#[test]
fn a_key_that_does_not_read_is_refused() {
    let refused = refusal(
        &app(),
        managed(Some("https://demo.example"), Some("not a key"), true),
    );

    assert_eq!(
        refused,
        MobileError::ManagedConfigurationInvalid {
            fault: ManagedConfigFault::UnreadableKey
        }
    );
}

#[test]
fn a_default_instance_over_plain_http_obeys_the_cleartext_policy() {
    let refused = refusal(&app(), managed(Some("http://intranet.example"), None, true));

    assert_eq!(refused, MobileError::CleartextRefused);
}

#[test]
fn a_default_instance_is_offered_without_locking_the_app() {
    let sign_in = app()
        .sign_in(
            managed(Some("https://demo.example/"), None, true),
            Arc::new(Opened::default()),
        )
        .expect("a sign-in");
    let state = sign_in.state();

    assert_eq!(
        state.default_instance.as_deref(),
        Some("https://demo.example")
    );
    assert_eq!(state.locked_instance, None);
}

#[test]
fn other_instances_not_allowed_locks_the_app_to_the_default() {
    let sign_in = app()
        .sign_in(
            managed(Some("https://demo.example"), None, false),
            Arc::new(Opened::default()),
        )
        .expect("a sign-in");
    let state = sign_in.state();

    assert_eq!(
        state.locked_instance.as_deref(),
        Some("https://demo.example")
    );
    assert_eq!(state.default_instance, state.locked_instance);
}

#[tokio::test]
async fn the_managed_key_is_trusted_without_a_prompt() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let key = served_key(&instance).await;
    let app = app();
    let browser = Arc::new(Opened::default());
    let sign_in = app
        .sign_in(
            managed(Some(instance.base_url()), Some(&key), false),
            Arc::clone(&browser) as Arc<dyn BrowserLauncher>,
        )
        .expect("a sign-in");

    signed_in(&app, &sign_in, &browser, instance.base_url()).await;
    let state = app.session().expect("signed in").state();

    assert!(
        matches!(state.trust, KeyTrust::Trusted { .. }),
        "{:?}",
        state.trust
    );
    assert!(matches!(state.sync, SyncState::Synced { .. }));
}

#[tokio::test]
async fn a_served_key_that_is_not_the_managed_one_is_never_trusted() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app();
    let browser = Arc::new(Opened::default());
    let sign_in = app
        .sign_in(
            managed(Some(instance.base_url()), Some(FOREIGN_KEY), true),
            Arc::clone(&browser) as Arc<dyn BrowserLauncher>,
        )
        .expect("a sign-in");

    signed_in(&app, &sign_in, &browser, instance.base_url()).await;
    let session = app.session().expect("signed in");
    let held = session.state();
    // Why: discard-ok: accepting the served key is the step a managed key
    // must refuse; the assertion below reads the outcome from the state.
    let _accepted = session.accept_changed_key().await;
    let state = session.state();

    assert_eq!(
        held.sync,
        SyncState::Stopped {
            stop: SyncStop::ManagedKeyMismatch
        }
    );
    assert!(
        matches!(held.trust, KeyTrust::Changed { .. }),
        "{:?}",
        held.trust
    );
    assert_eq!(
        state.sync,
        SyncState::Stopped {
            stop: SyncStop::ManagedKeyMismatch
        },
        "a manifest signed by another key is applied"
    );
    assert!(
        !matches!(state.trust, KeyTrust::Prompt { .. }),
        "{:?}",
        state.trust
    );
}
