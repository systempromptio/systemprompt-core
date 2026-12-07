//! What the tests share: a phone signed in through the browser flow and
//! handed to an `App`, a change-callback recorder, a wait on a snapshot, and
//! contract values to seed the instance with.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{TimeDelta, Utc};
use systemprompt_identifiers::{AgentName, CallId, ContextId};
use systemprompt_mobile::{
    App, AppFacts, BrowserLauncher, MobilePlatform, Session, SignInOptions, SignInPath,
};
use systemprompt_models::sessions::{
    ApprovalSession, ApprovalView, ExecutionMode, SessionProvenance, SessionState, SessionSummary,
};
use systemprompt_scripted_instance::ScriptedInstance;

pub(crate) const AGENT: &str = "scripted-agent";
const REDIRECT: &str = "http://127.0.0.1:47123/callback";

/// The browser sheet: every address it was opened with.
#[derive(Debug, Default)]
pub(crate) struct Sheet(Mutex<Vec<String>>);

impl Sheet {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// The last address the sheet was opened with, taken off it.
    pub(crate) fn take_last(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).pop()
    }

    /// How many addresses the sheet holds that no one has taken.
    pub(crate) fn opened(&self) -> usize {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).len()
    }
}

impl BrowserLauncher for Sheet {
    fn open(&self, url: String) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(url);
    }
}

/// An app signed in through the exported browser flow with its first key
/// trusted and first manifest applied, in the foreground.
///
/// The member policy is the one the instance signs into its manifest.
pub(crate) struct Phone {
    pub(crate) app: Arc<App>,
    pub(crate) session: Arc<Session>,
}

pub(crate) fn app() -> Arc<App> {
    app_with("1.0.0").unwrap()
}

/// The composition at `version`, with the host's in-memory credential vault
/// (the platform contract's host keystore) and a data directory of its own.
pub(crate) fn app_with(version: &str) -> Result<Arc<App>, systemprompt_mobile::MobileError> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let data = std::env::temp_dir().join(format!(
        "systemprompt-mobile-feature-tests-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    App::with_data_dir(
        AppFacts {
            app_id: "io.systemprompt.mobile".to_owned(),
            app_version: version.to_owned(),
            platform: MobilePlatform::Android,
            os_version: "15".to_owned(),
            product_features: Vec::new(),
            host: systemprompt_identifiers::HostId::new("fixture-host"),
            cleartext: systemprompt_mobile::CleartextPolicy {
                build: systemprompt_mobile::AppBuild::Debug,
                debug_hosts: Vec::new(),
            },
        },
        &data,
    )
}

pub(crate) async fn signed_in(instance: &ScriptedInstance) -> Phone {
    let app = app();
    let session = sign_in_on(&app, instance).await;
    Phone { app, session }
}

/// Signs `app` in to `instance` through the browser flow, trusts the first
/// key and puts the app in the foreground.
pub(crate) async fn sign_in_on(app: &App, instance: &ScriptedInstance) -> Arc<Session> {
    let sheet = Arc::new(Sheet::default());
    let sign_in = app
        .sign_in(
            SignInOptions {
                redirect: REDIRECT.to_owned(),
                device_name: Some("phone-1".to_owned()),
                managed: None,
                person: None,
            },
            Arc::clone(&sheet) as _,
        )
        .unwrap();
    sign_in
        .enter_address(instance.base_url().to_owned())
        .await
        .unwrap();
    sign_in.choose_path(SignInPath::Browser).await.unwrap();
    let url = sheet
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop()
        .expect("the browser sheet was opened");
    sign_in.browser_redirect(browse(&url).await).await.unwrap();
    let session = app.session().expect("the browser sign-in completes");
    session.accept_key().await.unwrap();
    assert!(
        app.feature_admission().is_ok(),
        "the first manifest is applied"
    );
    app.foreground();
    session
}

async fn browse(url: &str) -> String {
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
        .get(url)
        .send()
        .await
        .unwrap();
    response.headers()["location"].to_str().unwrap().to_owned()
}

/// Every snapshot a change callback was handed.
pub(crate) struct Seen<T>(Mutex<Vec<T>>);

impl<T: Clone> Seen<T> {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self(Mutex::new(Vec::new())))
    }

    pub(crate) fn push(&self, state: T) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(state);
    }

    pub(crate) fn all(&self) -> Vec<T> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Polls `read` until `done` accepts what it returns, and returns that.
pub(crate) async fn until<T: std::fmt::Debug>(
    read: impl Fn() -> T,
    done: impl Fn(&T) -> bool,
) -> T {
    let waited = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let state = read();
            if done(&state) {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    waited.unwrap_or_else(|_elapsed| {
        panic!("the surface never reached the awaited state: {:?}", read())
    })
}

pub(crate) fn agent() -> AgentName {
    AgentName::try_new(AGENT).unwrap()
}

pub(crate) fn summary(state: SessionState, age_minutes: i64) -> SessionSummary {
    let at = Utc::now() - TimeDelta::minutes(age_minutes);
    SessionSummary {
        context_id: ContextId::generate(),
        title: format!("remote session {age_minutes}"),
        agent: agent(),
        mode: ExecutionMode::Remote,
        provenance: SessionProvenance::Instance,
        state,
        pending_approvals: 0,
        archived: false,
        created_at: at,
        updated_at: at,
    }
}

pub(crate) fn approval(expires_in_minutes: i64) -> ApprovalView {
    let now = Utc::now();
    ApprovalView {
        call_id: CallId::generate(),
        session: Some(ApprovalSession {
            context_id: ContextId::generate(),
            agent: agent(),
            mode: ExecutionMode::Remote,
            provenance: SessionProvenance::Instance,
        }),
        tool: "edit".to_owned(),
        target: None,
        summary: "Edit src/lib.rs".to_owned(),
        input_hash: String::new(),
        session_allow: true,
        widening: None,
        rule: None,
        proposal: None,
        requested_at: now - TimeDelta::minutes(5),
        expires_at: now + TimeDelta::minutes(expires_in_minutes),
    }
}
