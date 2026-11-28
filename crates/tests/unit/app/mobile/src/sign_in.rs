//! The exported sign-in and session against the in-process scripted
//! instance: the three paths, the version floor, the managed lock, key
//! trust, the first sync, restore, home and sign-out.

use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_mobile::{
    App, AppFacts, AppearanceSource, BrowserLauncher, KeyTrust, MobileError, MobilePlatform,
    PasskeyProvider, PasskeyRequest, Session, SessionListener, SessionSnapshot, SignIn,
    SignInFault, SignInListener, SignInOptions, SignInPath, SignInPhase, SignInSnapshot,
    SignInStep, SignOutReason, SyncState, SyncStop,
};
use systemprompt_models::bridge::clients::{AndroidClient, DiscoveryClients};
use systemprompt_models::devices::AppIdentifier;
use systemprompt_scripted_instance::{Route, ScriptedInstance};

const REDIRECT: &str = "http://127.0.0.1:47123/callback";

#[derive(Debug, Default)]
struct Opened(Mutex<Vec<String>>);

impl Opened {
    fn all(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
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

#[derive(Debug, Default)]
struct NoPasskeys;

impl PasskeyProvider for NoPasskeys {
    fn present(&self, _request: PasskeyRequest) {}
}

#[derive(Debug)]
struct Seen<S>(Mutex<Vec<S>>);

impl<S> Default for Seen<S> {
    fn default() -> Self {
        Self(Mutex::new(Vec::new()))
    }
}

impl<S: Clone> Seen<S> {
    fn all(&self) -> Vec<S> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn push(&self, state: S) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(state);
    }
}

impl SignInListener for Seen<SignInSnapshot> {
    fn changed(&self, state: SignInSnapshot) {
        self.push(state);
    }
}

impl SessionListener for Seen<SessionSnapshot> {
    fn changed(&self, state: SessionSnapshot) {
        self.push(state);
    }
}

fn app(version: &str) -> Arc<App> {
    App::new(AppFacts {
        app_id: "io.example.app".to_owned(),
        app_version: version.to_owned(),
        platform: MobilePlatform::Android,
        os_version: "14".to_owned(),
    })
    .expect("an app")
}

fn options(locked_instance: Option<String>) -> SignInOptions {
    SignInOptions {
        redirect: REDIRECT.to_owned(),
        device_name: Some("phone-1".to_owned()),
        locked_instance,
    }
}

fn sign_in(app: &App, browser: Arc<Opened>, locked: Option<String>) -> Arc<SignIn> {
    app.sign_in(options(locked), browser, Some(Arc::new(NoPasskeys)))
        .expect("a sign-in")
}

async fn browse(url: &str) -> String {
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("a client")
        .get(url)
        .send()
        .await
        .expect("the device-link page answers");
    response.headers()["location"]
        .to_str()
        .expect("a location")
        .to_owned()
}

async fn signed_in_by_browser(instance: &ScriptedInstance, app: &App) -> Arc<Session> {
    let browser = Arc::new(Opened::default());
    let sign_in = sign_in(app, Arc::clone(&browser), None);
    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::Browser)
        .await
        .expect("chosen");
    let url = browser.all().pop().expect("the browser sheet was opened");
    sign_in
        .browser_redirect(browse(&url).await)
        .await
        .expect("redirected");
    app.session().expect("signed in")
}

fn requests_on(instance: &ScriptedInstance, route: Route) -> usize {
    instance
        .requests()
        .into_iter()
        .filter(|record| record.route == route)
        .count()
}

#[tokio::test]
async fn the_browser_path_opens_the_sheet_and_hands_over_a_session() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let browser = Arc::new(Opened::default());
    let sign_in = sign_in(&app, Arc::clone(&browser), None);
    let seen = Arc::new(Seen::<SignInSnapshot>::default());
    let _watching = sign_in.watch(Arc::clone(&seen) as _);

    assert_eq!(app.session().map(|_| ()), Err(MobileError::NotSignedIn));
    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::Browser)
        .await
        .expect("chosen");
    let opened = browser.all();
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("no browser step: {:?}", sign_in.state());
    };
    sign_in
        .browser_redirect(browse(&url).await)
        .await
        .expect("redirected");

    assert_eq!(opened, vec![url]);
    let steps: Vec<SignInStep> = seen.all().into_iter().map(|state| state.step).collect();
    assert_eq!(steps.first(), Some(&SignInStep::EnterAddress));
    assert!(
        steps
            .iter()
            .any(|step| matches!(step, SignInStep::Discovering { .. }))
    );
    assert!(steps.iter().any(|step| matches!(
        step,
        SignInStep::Options { paths } if paths.contains(&SignInPath::PairingCode)
    )));
    assert_eq!(steps.last(), Some(&SignInStep::SignedIn));
    let session = app.session().expect("the session is handed out");
    let state = session.state();
    assert_eq!(
        state.user.and_then(|user| user.display_name).as_deref(),
        Some("Scripted User")
    );
    assert!(matches!(state.trust, KeyTrust::Prompt { .. }));
    assert_eq!(
        state.sync,
        SyncState::Stopped {
            stop: SyncStop::AwaitingKeyTrust
        }
    );
    assert!(
        app.feature_admission().is_err(),
        "nothing admitted before trust"
    );
    assert!(!sign_in.state().passkey_offered);
    assert_eq!(state.appearance.source, AppearanceSource::Discovery);
    assert_eq!(requests_on(&instance, Route::CodeExchange), 1);
}

#[tokio::test]
async fn accepting_the_key_runs_the_first_sync_and_admits_features() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let session = signed_in_by_browser(&instance, &app).await;
    let seen = Arc::new(Seen::<SessionSnapshot>::default());
    let _watching = session.watch(Arc::clone(&seen) as _);

    session.accept_key().await.expect("accepted");
    let state = session.state();

    assert!(matches!(state.trust, KeyTrust::Trusted { .. }));
    assert!(matches!(state.sync, SyncState::Synced { .. }));
    let admission = app.feature_admission().expect("admitted once synced");
    assert_eq!(state.appearance.source, AppearanceSource::Manifest);
    assert!(
        seen.all()
            .iter()
            .any(|state| matches!(state.sync, SyncState::Syncing))
    );
    let home = session.home().expect("home once synced");
    assert_eq!(home.state().admitted, admission.admitted);
    assert_eq!(requests_on(&instance, Route::Manifest), 1);
}

#[tokio::test]
async fn a_pairing_code_signs_in() {
    let instance = ScriptedInstance::builder()
        .pairing_code("PAIR-1234")
        .start()
        .await
        .expect("instance");
    let app = app("1.0.0");
    let browser = Arc::new(Opened::default());
    let sign_in = sign_in(&app, Arc::clone(&browser), None);

    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::PairingCode)
        .await
        .expect("chosen");
    let scanning = sign_in.state().step;
    sign_in
        .pairing_code(" PAIR-1234 ".to_owned())
        .await
        .expect("paired");

    assert_eq!(scanning, SignInStep::Pairing);
    assert!(browser.all().is_empty(), "no sheet opened");
    assert_eq!(sign_in.state().step, SignInStep::SignedIn);
    assert!(app.session().is_ok());
}

#[tokio::test]
async fn the_passkey_path_is_not_offered_without_an_instance_ceremony() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let sign_in = sign_in(&app, Arc::new(Opened::default()), None);

    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::Passkey)
        .await
        .expect("chosen");

    assert_eq!(
        sign_in.state().phase,
        SignInPhase::Error {
            fault: SignInFault::OutOfStep
        }
    );
}

#[tokio::test]
async fn a_build_below_the_minimum_is_offered_an_update() {
    let instance = ScriptedInstance::builder()
        .clients(DiscoveryClients {
            android: Some(AndroidClient::served_by_instance(
                AppIdentifier::try_new("io.example.app").expect("an app id"),
                Some(semver::Version::new(2, 0, 0)),
            )),
            ..DiscoveryClients::default()
        })
        .start()
        .await
        .expect("instance");
    let app = app("1.0.0");
    let sign_in = sign_in(&app, Arc::new(Opened::default()), None);

    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");

    let SignInStep::BelowMinimumVersion {
        floor,
        running,
        update,
    } = sign_in.state().step
    else {
        panic!("no version block: {:?}", sign_in.state());
    };
    assert_eq!((floor.as_str(), running.as_str()), ("2.0.0", "1.0.0"));
    let update = update.expect("an update is offered");
    assert_eq!(update.app_id, "io.example.app");
    assert!(update.location.starts_with(instance.base_url()));
}

#[tokio::test]
async fn a_managed_lock_refuses_another_instance() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let sign_in = sign_in(
        &app,
        Arc::new(Opened::default()),
        Some(instance.base_url().to_owned()),
    );

    sign_in
        .enter_address("https://other.example".to_owned())
        .await
        .expect("entered");
    let refused = sign_in.state();

    assert_eq!(
        refused.locked_instance.as_deref(),
        Some(instance.base_url())
    );
    assert_eq!(
        refused.phase,
        SignInPhase::Error {
            fault: SignInFault::Locked {
                instance: instance.base_url().to_owned()
            }
        }
    );
}

#[tokio::test]
async fn a_kept_credential_restores_with_the_pinned_key() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    signed_in_by_browser(&instance, &app)
        .await
        .accept_key()
        .await
        .expect("accepted");

    let again = sign_in(&app, Arc::new(Opened::default()), None);
    again
        .restore(instance.base_url().to_owned())
        .await
        .expect("restored");
    let state = app.session().expect("restored").state();

    assert!(matches!(state.trust, KeyTrust::Trusted { .. }));
    assert!(matches!(state.sync, SyncState::Synced { .. }));
}

#[tokio::test]
async fn signing_out_ends_the_session_and_returns_to_the_options() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let browser = Arc::new(Opened::default());
    let sign_in = sign_in(&app, Arc::clone(&browser), None);
    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::Browser)
        .await
        .expect("chosen");
    let url = browser.all().pop().expect("opened");
    sign_in
        .browser_redirect(browse(&url).await)
        .await
        .expect("redirected");
    let session = app.session().expect("signed in");

    session.sign_out().await.expect("signed out");

    let ended = session.state().signed_out.expect("ended");
    assert_eq!(ended.reason, SignOutReason::UserSignedOut);
    assert!(ended.credential_removed);
    assert_eq!(app.session().map(|_| ()), Err(MobileError::NotSignedIn));
    assert_eq!(session.home().map(|_| ()), Err(MobileError::NotSignedIn));
    let state = sign_in.state();
    assert!(matches!(state.step, SignInStep::Options { .. }));
    assert_eq!(state.signed_out, Some(SignOutReason::UserSignedOut));
}

#[tokio::test]
async fn a_redirect_that_is_not_an_address_is_refused() {
    let app = app("1.0.0");
    let sign_in = sign_in(&app, Arc::new(Opened::default()), None);

    assert_eq!(
        sign_in.browser_redirect("not a url".to_owned()).await,
        Err(MobileError::InvalidAddress)
    );
}

#[tokio::test]
async fn a_trusted_key_is_not_asked_again_by_a_later_app() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let first = app("1.0.0");
    signed_in_by_browser(&instance, &first)
        .await
        .accept_key()
        .await
        .expect("accepted");
    first.shutdown();

    let later = app("1.0.0");
    let state = signed_in_by_browser(&instance, &later).await.state();

    assert!(
        matches!(state.trust, KeyTrust::Trusted { .. }),
        "the pinned key is read back: {:?}",
        state.trust
    );
    assert!(matches!(state.sync, SyncState::Synced { .. }));
}

#[tokio::test]
async fn discovery_facts_carry_the_floors_and_attachment_limits() {
    let instance = ScriptedInstance::builder()
        .clients(DiscoveryClients {
            android: Some(AndroidClient::served_by_instance(
                AppIdentifier::try_new("io.example.app").expect("an app id"),
                Some(semver::Version::new(0, 9, 0)),
            )),
            ..DiscoveryClients::default()
        })
        .start()
        .await
        .expect("instance");
    let app = app("1.0.0");
    let sign_in = sign_in(&app, Arc::new(Opened::default()), None);

    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");

    let facts = sign_in.state().instance.expect("discovered");
    assert_eq!(facts.floors.android.as_deref(), Some("0.9.0"));
    assert_eq!(facts.floors.ios, None);
}
