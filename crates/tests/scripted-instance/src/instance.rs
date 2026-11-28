//! The instance and its builder.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use systemprompt_models::a2a::AgentCard;
use systemprompt_models::bridge::clients::DiscoveryClients;
use systemprompt_models::bridge::heartbeat::HEARTBEAT_INTERVAL_SECS;
use systemprompt_models::documents::client::INLINE_UPLOAD_LIMIT;
use systemprompt_models::notifications::{CollapseKey, Notification, PushCategory, PushPayload};
use systemprompt_models::sessions::{ExecutionMode, InstanceModePolicy, ScheduleSummary};
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

use crate::error::ScriptedInstanceError;
use crate::event::Event;
use crate::manifest::ManifestFixture;
use crate::mobile::{
    ApprovalScript, LivePushToken, MobileStore, RecordedControl, RecordedDecision, SessionScript,
};
use crate::model::ModelFixture;
use crate::record::RequestRecord;
use crate::router;
use crate::routes::drive::DriveStore;
use crate::script::ModelScript;
use crate::state::{InstanceState, lock};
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
    pairing_codes: Vec<String>,
    clients: DiscoveryClients,
    mode_policy: Option<InstanceModePolicy>,
    upload_limit: Option<usize>,
    mobile: MobileStore,
}

impl ScriptedInstanceBuilder {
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

    /// A pairing code the code exchange redeems once, as if a signed-in
    /// client had shown it.
    pub fn pairing_code(mut self, code: impl Into<String>) -> Self {
        self.pairing_codes.push(code.into());
        self
    }

    /// The discovery document's `clients` section: each phone app's
    /// identifier, minimum version and where to get it.
    pub fn clients(mut self, clients: DiscoveryClients) -> Self {
        self.clients = clients;
        self
    }

    /// The modes the instance allows; every mode when not given. A mode it
    /// does not allow is reported disabled by the instance, and starting a
    /// `Remote` session it does not allow is refused.
    pub fn mode_policy(mut self, policy: InstanceModePolicy) -> Self {
        self.mode_policy = Some(policy);
        self
    }

    /// The largest attachment upload, in bytes; core's inline upload limit
    /// when not given.
    pub fn upload_limit(mut self, bytes: usize) -> Self {
        self.upload_limit = Some(bytes);
        self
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

        let base_url = format!("http://{addr}");
        let state = Arc::new(InstanceState {
            base_url: base_url.clone(),
            keys,
            hook_secret: format!("{:032x}", rand::random::<u128>()),
            arrivals: watch::Sender::new(0),
            codes: Mutex::new(self.pairing_codes),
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
            mobile: Mutex::new(self.mobile),
            mode_policy: self.mode_policy.unwrap_or_else(|| InstanceModePolicy {
                allowed: ExecutionMode::ALL.into_iter().collect(),
            }),
            clients: self.clients,
            upload_limit: self.upload_limit.unwrap_or(INLINE_UPLOAD_LIMIT),
            open_streams: AtomicUsize::new(0),
            refusing: AtomicBool::new(false),
            key_rotated: AtomicBool::new(false),
        });

        let app = router::router(Arc::clone(&state));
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

    pub fn base_url(&self) -> &str {
        &self.base_url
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
        lock(&self.state.mobile).push_tokens.get(fingerprint).cloned()
    }

    pub fn live_push_tokens(&self) -> usize {
        lock(&self.state.mobile).push_tokens.len()
    }

    /// Every approval decision a client sent, feedback included.
    pub fn decisions(&self) -> Vec<RecordedDecision> {
        lock(&self.state.mobile).decisions.clone()
    }

    /// Every control command a client sent.
    pub fn controls(&self) -> Vec<RecordedControl> {
        lock(&self.state.mobile).controls.clone()
    }

    pub fn schedules(&self) -> Vec<ScheduleSummary> {
        lock(&self.state.mobile).schedules.values().cloned().collect()
    }

    /// The bytes of every upload held, in upload-id order.
    pub fn uploads(&self) -> Vec<Vec<u8>> {
        lock(&self.state.mobile)
            .uploads
            .values()
            .map(|(_upload, bytes)| bytes.clone())
            .collect()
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
