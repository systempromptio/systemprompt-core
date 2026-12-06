//! The exported sign-in and session against the in-process scripted
//! instance: the three paths, the version floor, the managed lock, key
//! trust, the first sync, restore, home and sign-out.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use systemprompt_mobile::{
    App, AppFacts, AppearanceSource, BrowserLauncher, KeyTrust, ManagedConfig, MobileError,
    MobilePlatform, Session, SessionListener, SessionSnapshot, SignIn, SignInFault, SignInListener,
    SignInOptions, SignInPath, SignInPhase, SignInSnapshot, SignInStep, SignOutReason,
    SignedInInstance, SyncFault, SyncState, SyncStop,
};
use systemprompt_models::bridge::clients::{AndroidClient, DiscoveryClients};
use systemprompt_models::devices::AppIdentifier;
use systemprompt_scripted_instance::{PairingRefusal, Route, ScriptedInstance};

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

fn data_dir() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "systemprompt-mobile-tests-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

fn app_in(version: &str, data: &Path) -> Arc<App> {
    App::with_data_dir(
        AppFacts {
            app_id: "io.example.app".to_owned(),
            app_version: version.to_owned(),
            platform: MobilePlatform::Android,
            os_version: "14".to_owned(),
            product_features: Vec::new(),
            host: systemprompt_identifiers::HostId::new("fixture-host"),
            cleartext: systemprompt_mobile::CleartextPolicy {
                build: systemprompt_mobile::AppBuild::Debug,
                debug_hosts: Vec::new(),
            },
        },
        data,
    )
    .expect("an app")
}

fn app(version: &str) -> Arc<App> {
    app_in(version, &data_dir())
}

fn options(locked_instance: Option<String>) -> SignInOptions {
    SignInOptions {
        redirect: REDIRECT.to_owned(),
        device_name: Some("phone-1".to_owned()),
        managed: locked_instance.map(|instance| ManagedConfig {
            default_instance: Some(instance),
            pinned_manifest_key: None,
            other_instances_allowed: false,
        }),
        person: None,
    }
}

fn sign_in(app: &App, browser: Arc<Opened>, locked: Option<String>) -> Arc<SignIn> {
    app.sign_in(options(locked), browser).expect("a sign-in")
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
    let _watching = sign_in
        .watch(Arc::clone(&seen) as _)
        .await
        .expect("watched");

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

/// On `SignedIn`, reads the session from inside the callback: the user the
/// session knows, or `None` when `App::session` had nothing to give yet.
#[derive(Debug)]
struct ReadsSession {
    app: Arc<App>,
    read: Mutex<Vec<Option<String>>>,
}

impl SignInListener for ReadsSession {
    fn changed(&self, state: SignInSnapshot) {
        if state.step == SignInStep::SignedIn {
            let user = self.app.session().ok().map(|session| {
                session
                    .state()
                    .user
                    .and_then(|user| user.display_name)
                    .unwrap_or_default()
            });
            self.read
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(user);
        }
    }
}

#[tokio::test]
async fn the_session_is_readable_inside_the_signed_in_callback() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let browser = Arc::new(Opened::default());
    let sign_in = sign_in(&app, Arc::clone(&browser), None);
    let reads = Arc::new(ReadsSession {
        app: Arc::clone(&app),
        read: Mutex::new(Vec::new()),
    });
    let _watching = sign_in
        .watch(Arc::clone(&reads) as _)
        .await
        .expect("watched");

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

    let read = reads
        .read
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert_eq!(
        read,
        vec![Some("Scripted User".to_owned())],
        "one SignedIn callback, and the session it announces is already handed out"
    );
}

#[tokio::test]
async fn accepting_the_key_runs_the_first_sync_and_admits_features() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let session = signed_in_by_browser(&instance, &app).await;
    let seen = Arc::new(Seen::<SessionSnapshot>::default());
    let _watching = session
        .watch(Arc::clone(&seen) as _)
        .await
        .expect("watched");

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
    assert_eq!(
        state.features.as_ref(),
        Some(&admission),
        "the session snapshot carries what feature_admission reads"
    );
    assert!(
        seen.all()
            .iter()
            .any(|state| state.features.as_ref() == Some(&admission)),
        "the session listener is told the admission"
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
async fn a_refused_pairing_code_fails_with_a_typed_fault_and_retry_returns_to_pairing() {
    let instance = ScriptedInstance::builder()
        .refused_pairing_code("PAIR-OLD", PairingRefusal::Expired)
        .refused_pairing_code(
            "PAIR-BUSY",
            PairingRefusal::RateLimited {
                retry_after_secs: Some(30),
            },
        )
        .start()
        .await
        .expect("instance");
    let app = app("1.0.0");
    let sign_in = sign_in(&app, Arc::new(Opened::default()), None);
    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");
    sign_in
        .choose_path(SignInPath::PairingCode)
        .await
        .expect("chosen");

    let mut seen = Vec::new();
    for code in ["PAIR-OLD", "PAIR-BUSY", "PAIR-NEVER"] {
        sign_in.pairing_code(code.to_owned()).await.expect("sent");
        let state = sign_in.state();
        assert!(
            matches!(state.step, SignInStep::Failed { .. }),
            "{code}: the exchange failed"
        );
        seen.push(state.phase);
        sign_in.retry().await.expect("retried");
        assert_eq!(
            sign_in.state().step,
            SignInStep::Pairing,
            "{code}: back to typing"
        );
    }

    assert_eq!(
        seen,
        vec![
            SignInPhase::Error {
                fault: SignInFault::CodeExpired
            },
            SignInPhase::Error {
                fault: SignInFault::RateLimited {
                    retry_after_secs: Some(30)
                }
            },
            SignInPhase::Error {
                fault: SignInFault::CodeRejected
            },
        ]
    );
    assert!(app.session().is_err());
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

    let locked = instance.base_url().trim_end_matches('/');
    assert_eq!(refused.locked_instance.as_deref(), Some(locked));
    assert_eq!(refused.default_instance.as_deref(), Some(locked));
    assert_eq!(
        refused.phase,
        SignInPhase::Error {
            fault: SignInFault::Locked {
                instance: locked.to_owned()
            }
        }
    );
}

#[tokio::test]
async fn restoring_an_instance_held_live_is_refused_and_keeps_its_session() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let held = signed_in_by_browser(&instance, &app).await;
    held.accept_key().await.expect("accepted");

    let again = sign_in(&app, Arc::new(Opened::default()), None);
    assert_eq!(
        again.restore(instance.base_url().to_owned()).await,
        Err(MobileError::InstanceAlreadySignedIn)
    );
    let state = app.session().expect("still signed in").state();

    assert!(state.signed_out.is_none());
    assert!(matches!(state.trust, KeyTrust::Trusted { .. }));
    assert_eq!(listed(&app).len(), 1);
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
    let data = data_dir();
    let first = app_in("1.0.0", &data);
    signed_in_by_browser(&instance, &first)
        .await
        .accept_key()
        .await
        .expect("accepted");
    first.shutdown();

    let later = app_in("1.0.0", &data);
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

#[derive(Debug, Default)]
struct Threads {
    seen: Mutex<Vec<(std::thread::ThreadId, SignInStep)>>,
    reentry: Mutex<Option<Arc<SignIn>>>,
}

impl SignInListener for Threads {
    fn changed(&self, state: SignInSnapshot) {
        let inside = self
            .reentry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(sign_in) = inside {
            assert_eq!(sign_in.state().step, sign_in.state().step);
        }
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((std::thread::current().id(), state.step));
    }
}

#[tokio::test]
async fn callbacks_arrive_off_the_calling_thread_in_order_and_may_call_back() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let sign_in = sign_in(&app, Arc::new(Opened::default()), None);
    let threads = Arc::new(Threads::default());
    *threads
        .reentry
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&sign_in));
    let caller = std::thread::current().id();

    let _watching = sign_in
        .watch(Arc::clone(&threads) as _)
        .await
        .expect("watched");
    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered");

    let seen = threads
        .seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    assert!(seen.iter().all(|(thread, _)| *thread != caller));
    let steps: Vec<SignInStep> = seen.into_iter().map(|(_, step)| step).collect();
    assert_eq!(steps.first(), Some(&SignInStep::EnterAddress));
    let discovering = steps
        .iter()
        .position(|step| matches!(step, SignInStep::Discovering { .. }))
        .expect("discovering reported");
    let options = steps
        .iter()
        .position(|step| matches!(step, SignInStep::Options { .. }))
        .expect("options reported");
    assert!(discovering < options);
}

fn pin_file(data: &Path, instance: &str) -> PathBuf {
    let name: String = instance
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    data.join("key-pins").join(format!("{name}.pin"))
}

#[tokio::test]
async fn a_pin_that_does_not_read_back_is_a_fault_not_first_use() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let data = data_dir();
    let file = pin_file(&data, instance.base_url().trim_end_matches('/'));
    std::fs::create_dir_all(file.parent().expect("a parent")).expect("a directory");
    std::fs::write(&file, b"not a key").expect("written");
    let app = app_in("1.0.0", &data);

    let state = signed_in_by_browser(&instance, &app).await.state();

    assert!(
        !matches!(state.trust, KeyTrust::Prompt { .. }),
        "{:?}",
        state.trust
    );
    assert!(matches!(
        state.sync,
        SyncState::Failed {
            fault: SyncFault::PinUnreadable,
            ..
        }
    ));
}

#[tokio::test]
async fn a_pin_that_cannot_be_written_is_a_sync_fault() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let data = data_dir();
    let elsewhere = data.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("a directory");
    std::os::unix::fs::symlink(&elsewhere, data.join("key-pins")).expect("a link");
    let app = app_in("1.0.0", &data);
    let session = signed_in_by_browser(&instance, &app).await;

    session.accept_key().await.expect("accepted");
    let state = session.state();

    assert!(matches!(
        state.sync,
        SyncState::Failed {
            fault: SyncFault::PinUnwritable,
            ..
        }
    ));
    assert!(!matches!(state.trust, KeyTrust::Trusted { .. }));
}

#[cfg(not(feature = "all-slices"))]
#[tokio::test]
async fn a_required_capability_this_build_lacks_is_named_when_refused() {
    use systemprompt_identifiers::PhoneFeatureId;
    use systemprompt_models::bridge::manifest::{FeatureRule, PhoneMemberPolicy};

    let policy =
        PhoneMemberPolicy::try_new([(PhoneFeatureId::new("dictation"), FeatureRule::Required)])
            .expect("a policy");
    let instance = ScriptedInstance::builder()
        .member_policy(policy)
        .start()
        .await
        .expect("instance");
    let app = app("1.0.0");
    let session = signed_in_by_browser(&instance, &app).await;

    session.accept_key().await.expect("accepted");

    let SyncState::Stopped {
        stop: SyncStop::BuildRefused { missing },
    } = session.state().sync
    else {
        panic!("not refused: {:?}", session.state().sync);
    };
    assert!(missing.contains(&PhoneFeatureId::new("dictation")));
    assert_eq!(
        app.feature_admission().map(|_| ()),
        Err(MobileError::NotSynced)
    );
}

#[tokio::test]
async fn a_second_sync_asks_with_the_etag_it_read() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let session = signed_in_by_browser(&instance, &app).await;
    session.accept_key().await.expect("accepted");

    session.sync().await.expect("synced");

    let manifests: Vec<_> = instance
        .requests()
        .into_iter()
        .filter(|record| record.route == Route::Manifest)
        .collect();
    assert_eq!(manifests.len(), 2);
    assert!(manifests[1].headers.contains_key("if-none-match"));
}

#[tokio::test]
async fn no_snapshot_debug_prints_the_users_email() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let session = signed_in_by_browser(&instance, &app).await;
    session.accept_key().await.expect("accepted");

    let printed = format!(
        "{:?} {:?} {:?}",
        session.state(),
        session.state().user,
        session.home().map(|home| home.state())
    );

    assert!(
        session.state().user.and_then(|user| user.email).is_some(),
        "the email is known"
    );
    assert!(!printed.contains("scripted-user@example.test"), "{printed}");
}

#[tokio::test]
async fn sign_in_refuses_plain_http_outside_loopback_without_a_declared_host() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let address = "http://10.0.2.2:8080".to_owned();
    let app = App::with_data_dir(
        AppFacts {
            app_id: "io.example.app".to_owned(),
            app_version: "1.0.0".to_owned(),
            platform: MobilePlatform::Android,
            os_version: "14".to_owned(),
            product_features: Vec::new(),
            host: systemprompt_identifiers::HostId::new("fixture-host"),
            cleartext: systemprompt_mobile::CleartextPolicy {
                build: systemprompt_mobile::AppBuild::Release,
                debug_hosts: Vec::new(),
            },
        },
        &data_dir(),
    )
    .expect("an app");
    let sign_in = sign_in(&app, Arc::new(Opened::default()), None);

    assert_eq!(
        sign_in.enter_address(address.clone()).await,
        Err(MobileError::CleartextRefused)
    );
    assert_eq!(
        sign_in.restore(address.clone()).await,
        Err(MobileError::CleartextRefused)
    );
    assert!(instance.requests().is_empty(), "no connection was made");
    assert_eq!(
        app.sign_in(options(Some(address)), Arc::new(Opened::default()))
            .map(|_| ()),
        Err(MobileError::CleartextRefused)
    );
}

fn listed(app: &App) -> Vec<(String, bool, bool)> {
    app.signed_in_instances()
        .into_iter()
        .map(
            |SignedInInstance {
                 address,
                 active,
                 signed_out,
                 ..
             }| (address, active, signed_out),
        )
        .collect()
}

#[tokio::test]
async fn a_second_instance_joins_the_first_and_becomes_active() {
    let first = ScriptedInstance::builder()
        .start()
        .await
        .expect("first instance");
    let second = ScriptedInstance::builder()
        .start()
        .await
        .expect("second instance");
    let app = app("1.0.0");
    assert!(app.signed_in_instances().is_empty());

    signed_in_by_browser(&first, &app).await;
    signed_in_by_browser(&second, &app).await;

    let held = listed(&app);
    assert_eq!(held.len(), 2);
    assert!(!held[0].1);
    assert!(held[1].1);
    assert!(held.iter().all(|(_, _, signed_out)| !signed_out));
}

#[tokio::test]
async fn switching_makes_another_held_instance_active() {
    let first = ScriptedInstance::builder()
        .start()
        .await
        .expect("first instance");
    let second = ScriptedInstance::builder()
        .start()
        .await
        .expect("second instance");
    let app = app("1.0.0");
    signed_in_by_browser(&first, &app).await;
    signed_in_by_browser(&second, &app).await;
    let first_address = listed(&app)[0].0.clone();

    app.switch_instance(first_address.clone())
        .expect("switched");

    let held = listed(&app);
    assert!(held[0].1);
    assert!(!held[1].1);
    assert_eq!(
        app.switch_instance("https://unknown.example".to_owned()),
        Err(MobileError::NotSignedIn)
    );
    assert!(listed(&app)[0].1);
    assert_eq!(listed(&app)[0].0, first_address);
}

#[tokio::test]
async fn removing_an_instance_signs_it_out_and_leaves_the_other_active() {
    let first = ScriptedInstance::builder()
        .start()
        .await
        .expect("first instance");
    let second = ScriptedInstance::builder()
        .start()
        .await
        .expect("second instance");
    let app = app("1.0.0");
    let kept = signed_in_by_browser(&first, &app).await;
    let removed = signed_in_by_browser(&second, &app).await;
    let addresses: Vec<String> = listed(&app)
        .into_iter()
        .map(|(address, ..)| address)
        .collect();

    app.remove_instance(addresses[1].clone())
        .await
        .expect("removed");

    let ended = removed
        .state()
        .signed_out
        .expect("the removed session ended");
    assert_eq!(ended.reason, SignOutReason::UserSignedOut);
    assert!(ended.credential_removed);
    assert!(kept.state().signed_out.is_none());
    assert_eq!(listed(&app), vec![(addresses[0].clone(), true, false)]);
    app.session()
        .expect("the remaining instance is the active session");
    assert_eq!(
        app.remove_instance(addresses[1].clone()).await,
        Err(MobileError::NotSignedIn)
    );
}

#[tokio::test]
async fn signing_in_again_to_a_live_held_instance_is_refused_until_it_is_removed() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let early = sign_in(&app, Arc::new(Opened::default()), None);
    early
        .enter_address(instance.base_url().to_owned())
        .await
        .expect("entered before the first sign-in completed");
    let first = signed_in_by_browser(&instance, &app).await;

    assert_eq!(
        early.choose_path(SignInPath::Browser).await,
        Err(MobileError::InstanceAlreadySignedIn),
        "a sign-in that discovered the instance before it was held is refused at its next step"
    );
    let again = sign_in(&app, Arc::new(Opened::default()), None);
    for address in [
        instance.base_url().to_owned(),
        format!("{}/", instance.base_url().trim_end_matches('/')),
    ] {
        assert_eq!(
            again.enter_address(address.clone()).await,
            Err(MobileError::InstanceAlreadySignedIn),
            "{address}"
        );
    }
    assert!(first.state().signed_out.is_none());
    assert_eq!(listed(&app).len(), 1);

    let address = listed(&app)[0].0.clone();
    app.remove_instance(address).await.expect("removed");
    signed_in_by_browser(&instance, &app).await;

    assert_eq!(listed(&app).len(), 1);
    assert!(listed(&app)[0].1);
    assert!(!listed(&app)[0].2);
}

#[tokio::test]
async fn two_sign_ins_racing_to_one_instance_complete_once() {
    let instance = ScriptedInstance::builder().start().await.expect("instance");
    let app = app("1.0.0");
    let mut redirects = Vec::new();
    let mut attempts = Vec::new();
    for _ in 0..2 {
        let browser = Arc::new(Opened::default());
        let attempt = sign_in(&app, Arc::clone(&browser), None);
        attempt
            .enter_address(instance.base_url().to_owned())
            .await
            .expect("entered");
        attempt
            .choose_path(SignInPath::Browser)
            .await
            .expect("chosen");
        let url = browser.all().pop().expect("the browser sheet was opened");
        redirects.push(browse(&url).await);
        attempts.push(attempt);
    }

    let (first, second) = tokio::join!(
        attempts[0].browser_redirect(redirects[0].clone()),
        attempts[1].browser_redirect(redirects[1].clone()),
    );

    let outcomes = [first, second];
    assert_eq!(
        outcomes.iter().filter(|outcome| outcome.is_ok()).count(),
        1,
        "{outcomes:?}"
    );
    assert!(
        outcomes
            .iter()
            .any(|outcome| *outcome == Err(MobileError::InstanceAlreadySignedIn)),
        "{outcomes:?}"
    );
    assert_eq!(requests_on(&instance, Route::CodeExchange), 1);
    assert_eq!(listed(&app).len(), 1);
    assert!(app.session().is_ok());
}
