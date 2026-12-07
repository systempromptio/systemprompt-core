//! What the tests share: a phone platform of fakes, a signed-in session
//! reached through the browser flow, a recorder of reported states, and
//! contract values to seed the instance with.

use std::sync::Arc;
use std::time::Duration;

use chrono::{TimeDelta, Utc};
use shared::Shared;
use systemprompt_client::StreamPolicy;
use systemprompt_device::protocol::manifest::Manifest;
use systemprompt_device::protocol::origin::DebugCleartextHosts;
use systemprompt_device::secure::MemorySealer;
use systemprompt_harness::client::core::{
    ClientContext, Lifecycle, ManualClock, StateCell, Subscription, compiled_features,
};
use systemprompt_harness::client::session::{Session, SessionAction};
use systemprompt_harness::client::sign_in::{
    AppIdentity, ManagedConfiguration, MemberPolicySource, MemoryPins, MemoryStore,
    PasskeyAuthority, SealedVault, SignIn, SignInAction, SignInPath, SignInPlatform,
    SignInSettings, SignInStep, Unmanaged,
};
use systemprompt_identifiers::{
    AgentName, CallId, ContextId, DocumentId, DocumentRevisionId, HostId, NotificationId, UserId,
};
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use systemprompt_models::devices::DevicePlatform;
use systemprompt_models::documents::client::{DriveDetail, DriveDocument, DriveRevision};
use systemprompt_models::notifications::{
    ActionPrompt, Attention, AttentionReason, DeliveryState, Notification, NotificationKind,
};
use systemprompt_models::sessions::{
    ApprovalSession, ApprovalView, ExecutionMode, SessionProvenance, SessionState, SessionSummary,
};
use systemprompt_scripted_instance::{RequestRecord, Route, ScriptedInstance};
use url::Url;

pub(crate) const AGENT: &str = "scripted-agent";
pub(crate) const REDIRECT: &str = "http://127.0.0.1:47123/callback";

mod shared {
    use std::sync::{Arc, Mutex, PoisonError};

    /// A vector a callback appends to and a test reads.
    #[derive(Debug)]
    pub(crate) struct Shared<T>(Arc<Mutex<Vec<T>>>);

    impl<T> Clone for Shared<T> {
        fn clone(&self) -> Self {
            Self(Arc::clone(&self.0))
        }
    }

    impl<T: Clone> Shared<T> {
        pub(crate) fn new() -> Self {
            Self(Arc::new(Mutex::new(Vec::new())))
        }

        pub(crate) fn push(&self, value: T) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(value);
        }

        pub(crate) fn all(&self) -> Vec<T> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }
    }
}

/// Every state a machine reported, through its change callback.
pub(crate) struct Recorder<S> {
    seen: Shared<S>,
    _subscription: Subscription,
}

impl<S: Clone + PartialEq + Send + Sync + 'static> Recorder<S> {
    pub(crate) fn of(cell: &StateCell<S>) -> Self {
        let seen = Shared::new();
        let sink = seen.clone();
        let subscription = cell.on_change(move |state| sink.push(state.clone()));
        Self {
            seen,
            _subscription: subscription,
        }
    }

    pub(crate) fn states(&self) -> Vec<S> {
        self.seen.all()
    }

    /// Asserts the reported states pass through states matching each of
    /// `steps`, in that order (other states may come between).
    pub(crate) fn assert_passes(&self, steps: &[Step<'_, S>]) {
        let states = self.states();
        let mut from = 0;
        for (name, step) in steps {
            match states[from..].iter().position(step) {
                Some(offset) => from += offset + 1,
                None => panic!("no reported state after position {from} is {name}"),
            }
        }
    }
}

/// One step of [`Recorder::assert_passes`]: the name a failure reports, and the
/// test a reported state must pass.
pub(crate) type Step<'a, S> = (&'a str, &'a dyn Fn(&S) -> bool);

/// Waits until `cell` holds a state `done` accepts, and returns it.
pub(crate) async fn until<S: Clone + PartialEq + Send + Sync + 'static>(
    cell: &StateCell<S>,
    done: impl Fn(&S) -> bool,
) -> S {
    let mut receiver = cell.watch();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let state = S::clone(&receiver.borrow_and_update());
            if done(&state) {
                return state;
            }
            receiver.changed().await.unwrap();
        }
    })
    .await
    .expect("the machine never reached the awaited state")
}

/// The member policy the scripted instance holds beside its manifest.
#[derive(Debug, Clone, Default)]
pub(crate) struct ScriptedPolicy(pub(crate) PhoneMemberPolicy);

impl MemberPolicySource for ScriptedPolicy {
    fn member_policy(&self, _manifest: &Manifest) -> PhoneMemberPolicy {
        self.0.clone()
    }
}

pub(crate) fn fast() -> StreamPolicy {
    StreamPolicy {
        initial_backoff: Duration::from_millis(5),
        max_backoff: Duration::from_millis(20),
        max_attempts: 3,
    }
}

pub(crate) struct Fakes {
    pub(crate) store: Arc<MemoryStore>,
    pub(crate) clock: Arc<ManualClock>,
    pub(crate) lifecycle: Lifecycle,
    pub(crate) platform: SignInPlatform,
}

pub(crate) fn fakes(
    managed: Arc<dyn ManagedConfiguration>,
    passkeys: Option<Arc<dyn PasskeyAuthority>>,
    policy: PhoneMemberPolicy,
) -> Fakes {
    let store = Arc::new(MemoryStore::default());
    let clock = Arc::new(ManualClock::at(Utc::now()));
    let lifecycle = Lifecycle::default();
    let platform = SignInPlatform {
        vault: Arc::new(SealedVault::new(
            Arc::new(MemorySealer::for_tests()),
            Arc::clone(&store) as _,
        )),
        pins: Arc::new(MemoryPins::default()),
        managed,
        passkeys,
        policy: Arc::new(ScriptedPolicy(policy)),
        clock: Arc::clone(&clock) as _,
        lifecycle: lifecycle.clone(),
    };
    Fakes {
        store,
        clock,
        lifecycle,
        platform,
    }
}

pub(crate) fn settings(version: semver::Version) -> SignInSettings {
    SignInSettings {
        app: AppIdentity {
            host: HostId::new("harness"),
            platform: DevicePlatform::Android,
            version,
            device_name: Some("phone-1".to_owned()),
            device_fingerprint: Some("phone-1".to_owned()),
            cleartext: DebugCleartextHosts::none(),
        },
        redirect: Url::parse(REDIRECT).unwrap(),
        stream_policy: fast(),
        features: compiled_features(),
        product_features: Vec::new(),
        person: None,
    }
}

/// The redirect the instance's browser page answers `url` with, as a
/// browser following the sheet would see it.
pub(crate) async fn browse(url: &Url) -> Url {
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

/// A phone signed in through the browser flow with its first key trusted
/// and its first manifest applied.
pub(crate) struct Phone {
    pub(crate) fakes: Fakes,
    pub(crate) sign_in: SignIn,
    pub(crate) session: Session,
    pub(crate) context: ClientContext,
}

pub(crate) async fn signed_in(instance: &ScriptedInstance) -> Phone {
    signed_in_with(instance, PhoneMemberPolicy::default()).await
}

pub(crate) async fn signed_in_with(
    instance: &ScriptedInstance,
    policy: PhoneMemberPolicy,
) -> Phone {
    let fakes = fakes(Arc::new(Unmanaged), None, policy);
    let sign_in = SignIn::new(
        fakes.platform.clone(),
        settings(semver::Version::new(1, 0, 0)),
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
    let context = session.context().expect("the first manifest is applied");
    Phone {
        fakes,
        sign_in,
        session,
        context,
    }
}

pub(crate) fn requests_on(instance: &ScriptedInstance, route: Route) -> Vec<RequestRecord> {
    instance
        .requests()
        .into_iter()
        .filter(|record| record.route == route)
        .collect()
}

pub(crate) fn agent() -> AgentName {
    AgentName::try_new(AGENT).unwrap()
}

pub(crate) fn summary(
    mode: ExecutionMode,
    state: SessionState,
    age_minutes: i64,
) -> SessionSummary {
    let at = Utc::now() - TimeDelta::minutes(age_minutes);
    SessionSummary {
        context_id: ContextId::generate(),
        title: format!("{mode} session {age_minutes}"),
        agent: agent(),
        mode,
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

pub(crate) fn document(owner: &UserId) -> DriveDetail {
    let id = DocumentId::generate();
    let head = DocumentRevisionId::generate();
    let at = Utc::now().to_rfc3339();
    DriveDetail {
        document: DriveDocument {
            id: id.clone(),
            folder_id: None,
            name: "Plan".to_owned(),
            format: "markdown".to_owned(),
            mime_type: "text/markdown".to_owned(),
            head_revision_id: head.clone(),
            template_id: None,
            owner_user_id: owner.clone(),
            created_at: at.clone(),
            updated_at: at.clone(),
            size_bytes: Some(0),
            my_access: None,
        },
        head: DriveRevision {
            id: head,
            document_id: id,
            parent_revision_id: None,
            content_sha256: String::new(),
            author_user_id: owner.clone(),
            actor_kind: "user".to_owned(),
            origin_kind: "edit".to_owned(),
            message: None,
            created_at: at,
        },
        my_access: "owner".to_owned(),
        folder_path: None,
    }
}

pub(crate) fn notification(user: &UserId) -> Notification {
    let now = Utc::now();
    let kind = NotificationKind::new("approval.requested").unwrap();
    Notification {
        id: NotificationId::generate(),
        recipient: user.clone(),
        kind: kind.clone(),
        stream: None,
        actor: user.clone(),
        actor_is_agent: true,
        via_agent: Some(agent()),
        subjects: Vec::new(),
        attention: Attention::Human,
        attention_reason: AttentionReason::Default,
        action: ActionPrompt {
            prompt: "Review the call".to_owned(),
            open_url: None,
            document_id: None,
            comment_id: None,
            kind,
            actor: user.clone(),
        },
        title: "An approval is waiting".to_owned(),
        body: String::new(),
        coalesce_count: 1,
        first_event_at: now,
        last_event_at: now,
        created_at: now,
        read_at: None,
        seen_at: None,
        escalated_from: None,
        escalation_note: None,
        held_until: None,
        delivery_state: DeliveryState::Delivered,
    }
}
