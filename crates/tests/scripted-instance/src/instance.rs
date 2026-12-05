//! The instance and its builder.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use chrono::Utc;
use systemprompt_identifiers::{ContextId, NotificationId};
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::agui::AgUiEvent;
use systemprompt_models::brain::{BrainFact, BrainProposal, EnteredFact};
use systemprompt_models::bridge::clients::{AttachmentLimits, DiscoveryClients};
use systemprompt_models::bridge::governance_decisions::GovernanceDecisionView;
use systemprompt_models::bridge::heartbeat::HEARTBEAT_INTERVAL_SECS;
use systemprompt_models::bridge::manifest::PhoneMemberPolicy;
use systemprompt_models::documents::client::{DriveComment, DriveFolder, DrivePerson, DriveUpload};
use systemprompt_models::notifications::{CollapseKey, Notification, PushCategory, PushPayload};
use systemprompt_models::sessions::{
    ExecutionMode, InstanceModePolicy, ScheduleSummary, SessionState, TurnIndex,
};
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

use crate::access::{AppearanceScript, PairingRefusal, RefusedPairingCode};
use crate::error::ScriptedInstanceError;
use crate::event::Event;
use crate::harness::HarnessScript;
use crate::manifest::ManifestFixture;
use crate::mobile::{
    AndroidPackage, ApprovalScript, DocumentScript, LivePushToken, MobileStore, ReceivedDecision,
    RecordedControl, ScriptedEvent, SessionScript,
};
use crate::model::ModelFixture;
use crate::phone::PhoneScript;
use crate::record::RequestRecord;
use crate::router;
use crate::routes::brain::BrainStore;
use crate::routes::drive::DriveStore;
use crate::routes::release::HarnessRelease;
use crate::script::ModelScript;
use crate::state::{InstanceState, PersonGrant, lock};
use crate::token::Keys;
use crate::user::{TestPat, TestUser};
use crate::verdict::VerdictScript;

const WAIT_TIMEOUT: Duration = Duration::from_secs(HEARTBEAT_INTERVAL_SECS + 5);

#[derive(Debug, Clone, Default)]
pub struct ScriptedInstanceBuilder {
    user: TestUser,
    pat: Option<TestPat>,
    manifest: ManifestFixture,
    models: Vec<ModelFixture>,
    verdict: VerdictScript,
    script: ModelScript,
    title_reply: Option<String>,
    documents: Vec<(String, Vec<u8>)>,
    keys: Option<PathBuf>,
    port: u16,
    bind: Option<IpAddr>,
    public_origin: Option<String>,
    pairing_codes: Vec<String>,
    refused_pairing_codes: Vec<RefusedPairingCode>,
    refuse_credential_after_mints: Option<u32>,
    appearance: Option<AppearanceScript>,
    manifest_delay: Option<Duration>,
    clients: DiscoveryClients,
    harness: HarnessScript,
    mode_policy: Option<InstanceModePolicy>,
    android_package: Option<AndroidPackage>,
    harness_release: Option<HarnessRelease>,
    mobile: MobileStore,
    brain: BrainStore,
    decisions: Vec<GovernanceDecisionView>,
    mounted: Vec<Router>,
}

impl ScriptedInstanceBuilder {
    /// A governance decision the instance holds from the start, as if its
    /// govern hook had recorded it before this run.
    #[must_use]
    pub fn governance_decision(mut self, decision: GovernanceDecisionView) -> Self {
        self.decisions.push(decision);
        self
    }

    /// The brain off, as a profile that disables it: every brain route
    /// answers 404 `brain_disabled`.
    #[must_use]
    pub fn brain_disabled(mut self) -> Self {
        self.brain.enabled = false;
        self
    }

    /// The signed-in person is not an admin: listing the proposals answers
    /// 403 `brain_forbidden`, as the instance does for such a person.
    #[must_use]
    pub fn brain_proposals_forbidden(mut self) -> Self {
        self.brain.proposals_forbidden = true;
        self
    }

    /// A fact the brain holds from the start, as a person entered it: it is
    /// listed as proposed, owned by the scripted user as that user stands
    /// when this is called.
    #[must_use]
    pub fn brain_fact(mut self, entered: EnteredFact) -> Self {
        let _held = self.brain.enter(entered, &self.user.user_id);
        self
    }

    /// An open memory proposal of fact changes, pending from the start.
    #[must_use]
    pub fn brain_proposal(mut self, summary: impl Into<String>) -> Self {
        let _pending = self.brain.propose(summary.into(), None);
        self
    }

    pub fn with_routes(mut self, routes: Router) -> Self {
        self.mounted.push(routes);
        self
    }

    pub fn user(mut self, user: TestUser) -> Self {
        self.user = user;
        self
    }

    pub fn pat(mut self, pat: TestPat) -> Self {
        self.pat = Some(pat);
        self
    }

    pub fn manifest(mut self, manifest: ManifestFixture) -> Self {
        self.manifest = manifest;
        self
    }

    pub fn models(mut self, models: impl IntoIterator<Item = ModelFixture>) -> Self {
        self.models = models.into_iter().collect();
        self
    }

    pub fn verdict(mut self, verdict: VerdictScript) -> Self {
        self.verdict = verdict;
        self
    }

    pub fn script(mut self, script: ModelScript) -> Self {
        self.script = script;
        self
    }

    /// Answers every session-title call with `reply`: a model request that
    /// advertises no tool and carries one user message, and that no aside
    /// recognises. It takes no turn, is recorded with the purpose
    /// [`Aside::TITLE`](crate::Aside::TITLE) and is never unscripted. Without
    /// it a title call is an ordinary request and takes the next turn.
    pub fn title_reply(mut self, reply: impl Into<String>) -> Self {
        self.title_reply = Some(reply.into());
        self
    }

    /// Puts a document in the Drive store before the instance serves: it is
    /// in the manifest, its blob is served, and the change feed records it as
    /// created. A later document at the same path replaces the earlier one.
    pub fn document(mut self, path: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        self.documents.push((path.into(), bytes.into()));
        self
    }

    /// Signs with the keys held in the file at `path`, writing freshly
    /// generated ones there owner-only when it does not exist yet, in place of
    /// new keys on every start. Two starts with the same file serve the same
    /// manifest key, so an app that pinned the first still trusts the second.
    pub fn keys(mut self, path: impl Into<PathBuf>) -> Self {
        self.keys = Some(path.into());
        self
    }

    pub fn port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    /// The address to listen on; loopback when not given. An emulator or a
    /// container reaches the instance through a wider one, such as
    /// `0.0.0.0`.
    pub fn bind(mut self, addr: IpAddr) -> Self {
        self.bind = Some(addr);
        self
    }

    /// The origin the instance names itself by, in place of the address it
    /// listens on: `base_url()` and every URL it hands out (the issuer, the
    /// hook token endpoint, the inference gateway) start with it. An Android
    /// emulator reaching a host listener on `0.0.0.0` as
    /// `http://10.0.2.2:<port>` is given URLs it can follow.
    pub fn public_origin(mut self, origin: impl Into<String>) -> Self {
        let origin: String = origin.into();
        self.public_origin = Some(origin.trim_end_matches('/').to_owned());
        self
    }

    /// A pairing code the code exchange redeems once, as if a signed-in
    /// client had shown it.
    pub fn pairing_code(mut self, code: impl Into<String>) -> Self {
        self.pairing_codes.push(code.into());
        self
    }

    /// A code the code exchange refuses on every attempt, as `refusal` says.
    pub fn refused_pairing_code(
        mut self,
        code: impl Into<String>,
        refusal: PairingRefusal,
    ) -> Self {
        self.refused_pairing_codes.push(RefusedPairingCode {
            code: code.into(),
            refusal,
        });
        self
    }

    /// Answers `mints` session mints from the personal access token (a
    /// sign-in's own mint counts), then refuses the credential: every later
    /// mint, as at a restore or a refresh, and every session-token request
    /// is `401`.
    pub const fn refuse_credential_after_mints(mut self, mints: u32) -> Self {
        self.refuse_credential_after_mints = Some(mints);
        self
    }

    /// The appearance discovery and the manifest declare.
    pub fn appearance(mut self, appearance: AppearanceScript) -> Self {
        self.appearance = Some(appearance);
        self
    }

    /// Holds every manifest answer back by `delay`, so a client's syncing
    /// state can be observed.
    pub const fn manifest_delay(mut self, delay: Duration) -> Self {
        self.manifest_delay = Some(delay);
        self
    }

    /// The discovery document's `clients` section: each phone app's
    /// identifier, minimum version and where to get it, and the attachment
    /// limits.
    pub fn clients(mut self, clients: DiscoveryClients) -> Self {
        self.clients = clients;
        self
    }

    /// Whether the instance serves the harness host: its discovery offer
    /// and the manifest's refusal of a harness. Served with Drive, Brain and
    /// Governance admitted when not given.
    pub fn harness(mut self, harness: HarnessScript) -> Self {
        self.harness = harness;
        self
    }

    /// The attachment limits the discovery document reports and opening an
    /// upload enforces. Without them the instance accepts no attachment.
    pub fn attachment_limits(mut self, limits: AttachmentLimits) -> Self {
        self.clients.attachments = Some(limits);
        self
    }

    /// The modes the instance allows; every mode when not given. A mode it
    /// does not allow is reported disabled by the instance, and starting a
    /// `Remote` session it does not allow is refused.
    pub fn mode_policy(mut self, policy: InstanceModePolicy) -> Self {
        self.mode_policy = Some(policy);
        self
    }

    /// The phone member policy, signed into the manifest as `members`.
    pub fn member_policy(mut self, policy: PhoneMemberPolicy) -> Self {
        self.manifest = self.manifest.with_member_policy(policy);
        self
    }

    /// The Android app the download route serves, with the version the
    /// release feed names it by.
    pub fn android_package(
        mut self,
        version: impl Into<String>,
        bytes: impl Into<Vec<u8>>,
    ) -> Self {
        self.android_package = Some(AndroidPackage {
            version: version.into(),
            bytes: bytes.into(),
        });
        self
    }

    /// The harness release the harness feed and its download route serve,
    /// for every platform and channel, to a caller holding a credential the
    /// instance issued.
    pub fn harness_release(mut self, release: HarnessRelease) -> Self {
        self.harness_release = Some(release);
        self
    }

    /// A document the document routes serve, with its comments.
    pub fn phone_document(mut self, document: DocumentScript) -> Self {
        self.mobile.hold_document(document);
        self
    }

    /// A folder the document listing serves, inside its `parent_id`.
    pub fn document_folder(mut self, folder: DriveFolder) -> Self {
        self.mobile.document_folders.push(folder);
        self
    }

    /// A person the Drive's people lookup names.
    pub fn person(mut self, person: DrivePerson) -> Self {
        self.mobile.people.push(person);
        self
    }

    /// Every mark read is refused with `403` and `error_key`
    /// `mark_read_refused`, and changes nothing.
    pub const fn refuse_mark_read(mut self) -> Self {
        self.mobile.refuse_mark_read = true;
        self
    }

    /// Every push-token registration fails with `503` and `error_key`
    /// `push_registration_failed`, and registers nothing.
    pub const fn refuse_push_registration(mut self) -> Self {
        self.mobile.refuse_push_registration = true;
        self
    }

    /// Every fixture of `script`, added to what the builder holds. Its
    /// `clients` section, member policy and mode policy replace the
    /// builder's; its Android package is read from the file it names.
    pub fn phone_script(mut self, script: PhoneScript) -> Result<Self, ScriptedInstanceError> {
        let PhoneScript {
            sessions,
            approvals,
            schedules,
            agents,
            notifications,
            documents,
            document_folders,
            people,
            refuse_mark_read,
            refuse_push_registration,
            pairing_codes,
            refused_pairing_codes,
            refuse_credential_after_mints,
            appearance,
            manifest_delay_ms,
            clients,
            member_policy,
            mode_policy,
            android_package,
        } = script;
        if let Some(package) = android_package {
            let bytes =
                std::fs::read(&package.path).map_err(|source| ScriptedInstanceError::Read {
                    path: package.path.clone(),
                    source,
                })?;
            self = self.android_package(package.version, bytes);
        }
        if let Some(policy) = member_policy {
            self = self.member_policy(policy);
        }
        if let Some(policy) = mode_policy {
            self = self.mode_policy(policy);
        }
        self = self.clients(clients);
        self.refused_pairing_codes.extend(refused_pairing_codes);
        if let Some(mints) = refuse_credential_after_mints {
            self = self.refuse_credential_after_mints(mints);
        }
        if let Some(appearance) = appearance {
            self = self.appearance(appearance);
        }
        if let Some(delay) = manifest_delay_ms {
            self = self.manifest_delay(Duration::from_millis(delay));
        }
        self = sessions.into_iter().fold(self, Self::session);
        self = approvals.into_iter().fold(self, Self::approval);
        self = schedules.into_iter().fold(self, Self::schedule);
        self = agents.into_iter().fold(self, Self::agent);
        self = notifications.into_iter().fold(self, Self::notification);
        self = documents.into_iter().fold(self, Self::phone_document);
        self = document_folders
            .into_iter()
            .fold(self, Self::document_folder);
        self = people.into_iter().fold(self, Self::person);
        self.mobile.refuse_mark_read |= refuse_mark_read;
        self.mobile.refuse_push_registration |= refuse_push_registration;
        Ok(pairing_codes.into_iter().fold(self, Self::pairing_code))
    }

    /// A session the instance holds and the log its stream serves.
    pub fn session(mut self, session: SessionScript) -> Self {
        self.mobile.hold(session);
        self
    }

    pub fn approval(mut self, approval: ApprovalScript) -> Self {
        self.mobile.hold_approval(approval);
        self
    }

    pub fn schedule(mut self, schedule: ScheduleSummary) -> Self {
        self.mobile.schedules.insert(schedule.id.clone(), schedule);
        self
    }

    pub fn agent(mut self, agent: AgentCard) -> Self {
        self.mobile.agents.push(agent);
        self
    }

    /// A notification already in the feed when the instance starts.
    pub fn notification(mut self, notification: Notification) -> Self {
        self.mobile.notifications.push(notification);
        self
    }

    pub async fn start(self) -> Result<ScriptedInstance, ScriptedInstanceError> {
        let keys = match &self.keys {
            Some(path) => Keys::load_or_generate(path)?,
            None => Keys::generate(),
        };
        let port = self.port;
        let host = self.bind.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        let listener = TcpListener::bind((host, port))
            .await
            .map_err(|source| ScriptedInstanceError::Bind { port, source })?;
        let addr = listener
            .local_addr()
            .map_err(|source| ScriptedInstanceError::Bind { port, source })?;

        let base_url = self
            .public_origin
            .unwrap_or_else(|| format!("http://{addr}"));
        let mode_policy = match self.mode_policy {
            Some(policy) => policy,
            None => InstanceModePolicy::try_new(ExecutionMode::ALL)?,
        };
        let state = Arc::new(InstanceState {
            base_url: base_url.clone(),
            keys,
            hook_secret: format!("{:032x}", rand::random::<u128>()),
            arrivals: watch::Sender::new(0),
            codes: Mutex::new(self.pairing_codes),
            redeemed: Mutex::new(Vec::new()),
            pairing_refusals: self.refused_pairing_codes,
            credential_mints: AtomicU32::new(0),
            refuse_credential_after_mints: self.refuse_credential_after_mints,
            appearance: self.appearance,
            manifest_delay: self.manifest_delay,
            manifests_served: AtomicUsize::new(0),
            manifest_dated: Mutex::new(Utc::now()),
            user: self.user,
            pat: self.pat.unwrap_or_else(TestPat::fixture),
            manifest: self.manifest,
            models: self.models,
            verdict: self.verdict,
            script: self.script,
            title_reply: self.title_reply,
            requests: Mutex::new(Vec::new()),
            consumed_turns: AtomicUsize::new(0),
            consumer: Mutex::default(),
            drive: Mutex::new(DriveStore::holding(self.documents)),
            brain: Mutex::new(self.brain),
            decisions: Mutex::new(self.decisions),
            mobile: Mutex::new(self.mobile),
            mode_policy,
            clients: self.clients,
            harness: self.harness,
            android_package: self.android_package,
            harness_release: self.harness_release,
            open_streams: AtomicUsize::new(0),
            refusing: AtomicBool::new(false),
            key_rotated: AtomicBool::new(false),
            person: Mutex::new(PersonGrant::default()),
        });

        let app = router::router(Arc::clone(&state), self.mounted);
        let (shutdown, stopped) = oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    if stopped.await.is_err() {
                        tracing::debug!("scripted instance dropped");
                    }
                })
                .await
        });

        tracing::info!(%addr, "scripted instance listening");
        Ok(ScriptedInstance {
            addr,
            base_url,
            state,
            server,
            shutdown,
        })
    }
}

#[derive(Debug)]
pub struct ScriptedInstance {
    addr: SocketAddr,
    base_url: String,
    state: Arc<InstanceState>,
    server: JoinHandle<std::io::Result<()>>,
    shutdown: oneshot::Sender<()>,
}

impl ScriptedInstance {
    pub fn builder() -> ScriptedInstanceBuilder {
        ScriptedInstanceBuilder::default()
    }

    /// Creates an open memory proposal on a running instance.
    pub fn propose(&self, summary: impl Into<String>) -> BrainProposal {
        lock(&self.state.brain).propose(summary.into(), None)
    }

    /// Every governance decision the instance holds, in the order recorded.
    pub fn governance_decisions(&self) -> Vec<GovernanceDecisionView> {
        lock(&self.state.decisions).clone()
    }

    /// Every fact the brain holds, in the order entered.
    pub fn brain_facts(&self) -> Vec<BrainFact> {
        lock(&self.state.brain).facts.clone()
    }

    /// Every proposal the brain holds, decided ones included.
    pub fn brain_proposals(&self) -> Vec<BrainProposal> {
        lock(&self.state.brain).proposals.clone()
    }

    /// How many times a client listed the proposals.
    pub fn brain_proposal_lists(&self) -> usize {
        lock(&self.state.brain).proposal_lists
    }

    /// The origin the instance names itself by: the public origin when one
    /// was given, otherwise the address it listens on.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The address the instance listens on, whatever origin it names.
    pub fn local_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn pat(&self) -> &TestPat {
        &self.state.pat
    }

    pub fn user(&self) -> &TestUser {
        &self.state.user
    }

    pub fn manifest(&self) -> &ManifestFixture {
        &self.state.manifest
    }

    pub fn models(&self) -> &[ModelFixture] {
        &self.state.models
    }

    pub fn verdict(&self) -> &VerdictScript {
        &self.state.verdict
    }

    pub fn script(&self) -> &ModelScript {
        &self.state.script
    }

    pub fn requests(&self) -> Vec<RequestRecord> {
        lock(&self.state.requests).clone()
    }

    pub fn unscripted_requests(&self) -> Vec<RequestRecord> {
        let mut requests = self.requests();
        requests.retain(|record| record.unscripted);
        requests
    }

    pub fn unconsumed_turns(&self) -> usize {
        let consumed = self.state.consumed_turns.load(Ordering::SeqCst);
        self.state.script.turns.len().saturating_sub(consumed)
    }

    /// Refuses every credential with 401 from now on, or accepts them again.
    pub fn refuse_credentials(&self, refusing: bool) {
        self.state.refusing.store(refusing, Ordering::SeqCst);
    }

    /// Signs every manifest and answers the key route with the other key
    /// from now on, as an instance whose signing key changed.
    pub fn rotate_manifest_key(&self) {
        self.state.key_rotated.store(true, Ordering::SeqCst);
    }

    /// Raises a notification: it joins the feed, and when no session stream
    /// is open, so no foreground app would see it, the push stub records
    /// what a push would carry: the id, the category and the collapse key,
    /// nothing else. Returns the recorded push, if one was.
    pub fn raise(
        &self,
        notification: Notification,
        category: PushCategory,
        collapse_key: CollapseKey,
    ) -> Option<PushPayload> {
        let foreground = self.state.open_streams.load(Ordering::SeqCst) > 0;
        let push = PushPayload::new(notification.id.clone(), category, collapse_key);
        let mut mobile = lock(&self.state.mobile);
        mobile.notifications.push(notification);
        if foreground {
            return None;
        }
        mobile.pushes.push(push.clone());
        Some(push)
    }

    /// Every push the stub recorded, in order.
    pub fn pushes(&self) -> Vec<PushPayload> {
        lock(&self.state.mobile).pushes.clone()
    }

    /// The live push token of the device enrolled under `fingerprint`.
    pub fn push_token(&self, fingerprint: &str) -> Option<LivePushToken> {
        lock(&self.state.mobile)
            .push_tokens
            .get(fingerprint)
            .cloned()
    }

    pub fn live_push_tokens(&self) -> usize {
        lock(&self.state.mobile).push_tokens.len()
    }

    /// Every approval decision a client sent, feedback included.
    pub fn decisions(&self) -> Vec<ReceivedDecision> {
        lock(&self.state.mobile).decisions.clone()
    }

    /// Every control command a client sent.
    pub fn controls(&self) -> Vec<RecordedControl> {
        lock(&self.state.mobile).controls.clone()
    }

    /// Appends an event to a held session's log, numbered after the last, as
    /// a session that went on running would; a later connection serves it.
    /// False when the instance holds no such session.
    pub fn append_event(&self, context_id: &ContextId, turn: TurnIndex, event: AgUiEvent) -> bool {
        let mut mobile = lock(&self.state.mobile);
        let Some(held) = mobile.sessions.get_mut(context_id.as_str()) else {
            return false;
        };
        held.script.events.push(ScriptedEvent { turn, event });
        held.delivered = false;
        true
    }

    pub fn set_session_state(&self, context_id: &ContextId, state: SessionState) -> bool {
        let mut mobile = lock(&self.state.mobile);
        let Some(held) = mobile.sessions.get_mut(context_id.as_str()) else {
            return false;
        };
        held.script.summary.state = state;
        true
    }

    pub fn schedules(&self) -> Vec<ScheduleSummary> {
        lock(&self.state.mobile)
            .schedules
            .values()
            .cloned()
            .collect()
    }

    /// Every upload a client opened, in upload-id order.
    pub fn uploads(&self) -> Vec<DriveUpload> {
        lock(&self.state.mobile).uploads.values().cloned().collect()
    }

    /// The comments on a scripted document, those clients added included.
    pub fn document_comments(&self, document_id: &str) -> Vec<DriveComment> {
        lock(&self.state.mobile)
            .documents
            .get(document_id)
            .map(|document| document.comments.clone())
            .unwrap_or_default()
    }

    /// The notifications a client has marked seen, in the order it did.
    pub fn seen_notifications(&self) -> Vec<NotificationId> {
        lock(&self.state.mobile).seen.clone()
    }

    /// The feed as the instance holds it now, read stamps included.
    pub fn notifications(&self) -> Vec<Notification> {
        lock(&self.state.mobile).notifications.clone()
    }

    /// The scripted sessions whose log no stream has served to the end.
    pub fn unconsumed_streams(&self) -> Vec<String> {
        lock(&self.state.mobile)
            .sessions
            .iter()
            .filter(|(_, held)| !held.delivered)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The session streams open now.
    pub fn open_streams(&self) -> usize {
        self.state.open_streams.load(Ordering::SeqCst)
    }

    pub async fn wait_for(&self, event: Event) -> Result<RequestRecord, ScriptedInstanceError> {
        let mut arrivals = self.state.arrivals.subscribe();
        let arrived = async {
            loop {
                let recorded = self
                    .requests()
                    .into_iter()
                    .find(|record| event.matches(record));
                if let Some(record) = recorded {
                    return record;
                }
                if arrivals.changed().await.is_err() {
                    std::future::pending::<()>().await;
                }
            }
        };
        tokio::time::timeout(WAIT_TIMEOUT, arrived)
            .await
            .map_err(|_elapsed| ScriptedInstanceError::WaitTimedOut {
                event,
                waited: WAIT_TIMEOUT,
            })
    }

    pub async fn shutdown(self) -> Result<(), ScriptedInstanceError> {
        let Self {
            server, shutdown, ..
        } = self;
        drop(shutdown);
        server.await?.map_err(ScriptedInstanceError::Serve)
    }
}
