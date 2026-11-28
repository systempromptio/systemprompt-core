//! What the tests share: a phone signed in through the browser flow and
//! handed to an `App`, a change-callback recorder, a wait on a snapshot, and
//! contract values to seed the instance with.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use chrono::{TimeDelta, Utc};
use systemprompt_client::StreamPolicy;
use systemprompt_device::protocol::manifest::Manifest;
use systemprompt_device::secure::MemorySealer;
use systemprompt_harness::client::core::{Lifecycle, ManualClock};
use systemprompt_harness::client::session::{Session, SessionAction};
use systemprompt_harness::client::sign_in::{
    AppIdentity, MemberPolicySource, MemoryPins, MemoryStore, SealedVault, SignIn, SignInAction,
    SignInPath, SignInPlatform, SignInSettings, SignInStep, Unmanaged,
};
use systemprompt_identifiers::{AgentName, CallId, ContextId};
use systemprompt_mobile::{App, AppFacts, MobilePlatform, SignedIn};
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use systemprompt_models::devices::DevicePlatform;
use systemprompt_models::sessions::{
    ApprovalView, ExecutionMode, SessionProvenance, SessionState, SessionSummary,
};
use systemprompt_scripted_instance::ScriptedInstance;
use url::Url;

pub(crate) const AGENT: &str = "scripted-agent";
const REDIRECT: &str = "http://127.0.0.1:47123/callback";

#[derive(Debug, Clone, Default)]
struct ScriptedPolicy(PhoneMemberPolicy);

impl MemberPolicySource for ScriptedPolicy {
    fn member_policy(&self, _manifest: &Manifest) -> PhoneMemberPolicy {
        self.0.clone()
    }
}

/// A phone signed in with its first key trusted and first manifest
/// applied, handed to an app in the foreground.
pub(crate) struct Phone {
    pub(crate) app: Arc<App>,
    pub(crate) session: Session,
    _sign_in: SignIn,
}

pub(crate) fn app() -> Arc<App> {
    App::new(AppFacts {
        app_id: "io.systemprompt.mobile".to_owned(),
        app_version: "1.0.0".to_owned(),
        platform: MobilePlatform::Android,
        os_version: "15".to_owned(),
    })
    .unwrap()
}

pub(crate) async fn signed_in(instance: &ScriptedInstance) -> Phone {
    signed_in_with(instance, PhoneMemberPolicy::default()).await
}

pub(crate) async fn signed_in_with(
    instance: &ScriptedInstance,
    policy: PhoneMemberPolicy,
) -> Phone {
    let store = Arc::new(MemoryStore::default());
    let platform = SignInPlatform {
        vault: Arc::new(SealedVault::new(
            Arc::new(MemorySealer::for_tests()),
            Arc::clone(&store) as _,
        )),
        pins: Arc::new(MemoryPins::default()),
        managed: Arc::new(Unmanaged),
        passkeys: None,
        policy: Arc::new(ScriptedPolicy(policy)),
        clock: Arc::new(ManualClock::at(Utc::now())) as _,
        lifecycle: Lifecycle::default(),
    };
    let sign_in = SignIn::new(
        platform,
        SignInSettings {
            app: AppIdentity {
                platform: DevicePlatform::Android,
                version: semver::Version::new(1, 0, 0),
                device_name: Some("phone-1".to_owned()),
                device_fingerprint: Some("phone-1".to_owned()),
            },
            redirect: Url::parse(REDIRECT).unwrap(),
            stream_policy: StreamPolicy {
                initial_backoff: Duration::from_millis(5),
                max_backoff: Duration::from_millis(20),
                max_attempts: 3,
            },
        },
    );
    sign_in
        .act(SignInAction::EnterAddress(instance.base_url().to_owned()))
        .await;
    sign_in
        .act(SignInAction::ChoosePath(SignInPath::Browser))
        .await;
    let SignInStep::Browser { url } = sign_in.state().step else {
        panic!("no browser step: {:?}", sign_in.state());
    };
    let redirect = browse(&url).await;
    let session = sign_in
        .act(SignInAction::BrowserRedirect(redirect))
        .await
        .expect("the browser sign-in completes");
    session.act(SessionAction::AcceptKey).await;
    assert!(session.context().is_some(), "the first manifest is applied");
    let app = app();
    app.enter_session(SignedIn::follow(session.clone(), app.lifecycle()).unwrap());
    app.foreground();
    Phone {
        app,
        session,
        _sign_in: sign_in,
    }
}

async fn browse(url: &Url) -> Url {
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
        .get(url.clone())
        .send()
        .await
        .unwrap();
    let location = response.headers()["location"].to_str().unwrap();
    Url::parse(location).unwrap()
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
        created_at: at,
        updated_at: at,
    }
}

pub(crate) fn approval(expires_in_minutes: i64) -> ApprovalView {
    let now = Utc::now();
    ApprovalView {
        call_id: CallId::generate(),
        context_id: ContextId::generate(),
        agent: agent(),
        mode: ExecutionMode::Remote,
        provenance: SessionProvenance::Instance,
        tool: "edit".to_owned(),
        summary: "Edit src/lib.rs".to_owned(),
        widening: None,
        requested_at: now - TimeDelta::minutes(5),
        expires_at: now + TimeDelta::minutes(expires_in_minutes),
    }
}
