//! A scripted desktop behind an in-memory relay: it claims, accepts the
//! phone's pairing and reconnects with the protocol crate's desktop side,
//! serves the events stream and answers requests, and can close the socket or
//! forget the phone on cue.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use systemprompt_mobile::{
    EVENTS_PATH, LinkFault, LinkFuture, PhoneRelayEnd, PhoneRelaySocket, RelayAccess, RelayClaim,
    RelayClaimed, RemoteAnswer, RemoteRefusal, RemoteRequest,
};
use systemprompt_remote::desktop::{
    DesktopLines, DesktopRouter, DesktopWire, LineId, LineTake, Routed, RouterLimits,
};
use systemprompt_remote::error::RemoteResult;
use systemprompt_remote::keys::{KeyPair, PublicKey};
use systemprompt_remote::mux::{MuxEvent, OpenRequest, StreamHeaders};
use systemprompt_remote::pairing::{Pairing, PairingToken, ShownPairing};
use systemprompt_remote::peer::Peer;
use systemprompt_remote::session::{AcceptPolicy, Accepted, SessionOptions, Wire, accept};
use systemprompt_remote::{RemoteProtocol, RemoteSessionId};
use systemprompt_remote_wire::ids::PeerId;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::task::JoinHandle;

pub const SESSION: &str = "ses_001a1986eff6b02459a95c30ff";

pub fn protocol() -> RemoteProtocol {
    RemoteProtocol::new(b"fixture-prologue".to_vec(), "fixture://pair#")
}

pub fn now_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("after the epoch")
            .as_millis(),
    )
    .expect("fits")
}

enum Out {
    Bytes(Vec<u8>),
    Close(u16),
}

#[derive(Default)]
pub struct Desk {
    pub phone: Option<PublicKey>,
    pub knows_phone: bool,
    pub requests: Vec<RemoteRequest>,
    pub refuse: Option<RemoteRefusal>,
    pub claims: Vec<RelayClaim>,
    pub claim_refusal: Option<LinkFault>,
    pub resumes: Vec<bool>,
    pub sessions: Vec<RemoteSessionId>,
    pub closed: Option<String>,
    pub revoked: Vec<(String, String, String)>,
    parked: Option<(Peer, u64, Option<u32>)>,
    wire: Option<UnboundedSender<Out>>,
    serving: Option<JoinHandle<()>>,
}

pub struct ScriptedDesktop {
    pub key: KeyPair,
    pub pairing: Pairing,
    pub protocol: RemoteProtocol,
    pub desk: Mutex<Desk>,
}

impl std::fmt::Debug for ScriptedDesktop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ScriptedDesktop")
    }
}

impl ScriptedDesktop {
    pub fn new(key: KeyPair, pairing: Pairing) -> Arc<Self> {
        Arc::new(Self {
            key,
            pairing,
            protocol: protocol(),
            desk: Mutex::new(Desk {
                knows_phone: true,
                ..Desk::default()
            }),
        })
    }

    pub fn with<T>(&self, read: impl FnOnce(&mut Desk) -> T) -> T {
        read(&mut self.desk.lock().expect("desk"))
    }

    pub fn close(&self, code: u16) {
        if let Some(wire) = self.with(|desk| desk.wire.clone()) {
            wire.send(Out::Close(code)).expect("the socket is open");
        }
    }
}

struct Policy(Arc<ScriptedDesktop>);

impl AcceptPolicy for Policy {
    fn protocol(&self) -> &RemoteProtocol {
        &self.0.protocol
    }
    fn pairing(&self) -> Option<ShownPairing> {
        Some(self.0.pairing.shown())
    }
    fn used(&self, _token: &PairingToken) -> bool {
        false
    }
    fn claim(&self, _token: &PairingToken) -> bool {
        true
    }
    fn device(&self, phone: &PublicKey) -> bool {
        self.0
            .with(|desk| desk.knows_phone && desk.phone.as_ref() == Some(phone))
    }
    fn session(&self, id: &RemoteSessionId, _phone: &PublicKey) -> Option<u32> {
        self.0.with(|desk| {
            desk.parked
                .as_ref()
                .filter(|(peer, ..)| peer.session().id() == id)
                .map(|(peer, ..)| peer.session().received())
        })
    }
    fn now(&self) -> u64 {
        now_ms()
    }
}

struct Host {
    router: Mutex<DesktopRouter>,
    out: UnboundedSender<Out>,
    gone: AtomicBool,
}

impl DesktopLines for Host {
    fn take(&self, line: LineId) -> LineTake {
        self.router.lock().expect("router").take(line).take
    }
    fn reject(&self, line: LineId) {
        self.router.lock().expect("router").reject(line);
    }
    fn seal(&self, line: LineId, ciphertext: Vec<u8>) -> Option<Vec<u8>> {
        self.router.lock().expect("router").seal(line, ciphertext)
    }
    async fn changed(&self, _line: LineId) {
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    async fn send(&self, bytes: Vec<u8>) -> RemoteResult<()> {
        // Why: a socket the test closed drops what the desktop still writes.
        let _gone = self.out.send(Out::Bytes(bytes));
        Ok(())
    }
}

impl Host {
    async fn next(&self, line: LineId) -> Option<Vec<u8>> {
        loop {
            match self.take(line) {
                LineTake::Message(ciphertext) => return Some(ciphertext),
                LineTake::Failed(_) => return None,
                LineTake::Empty if self.gone.load(Ordering::Acquire) => return None,
                LineTake::Empty => self.changed(line).await,
            }
        }
    }

    async fn send_sealed(&self, line: LineId, sealed: Vec<Vec<u8>>) {
        for ciphertext in sealed {
            if let Some(bytes) = self.seal(line, ciphertext) {
                self.send(bytes).await.expect("queued");
            }
        }
    }
}

async fn feed(
    mut end: PhoneRelayEnd,
    host: Arc<Host>,
    mut out: UnboundedReceiver<Out>,
    opened: UnboundedSender<LineId>,
) {
    loop {
        tokio::select! {
            sent = end.sent() => {
                let Some(bytes) = sent else { break };
                let routed = host.router.lock().expect("router").route(&bytes);
                if let Routed::Opened { line, .. } = routed {
                    let _unheard = opened.send(line);
                }
            },
            next = out.recv() => match next {
                Some(Out::Bytes(bytes)) => {
                    if !end.deliver(bytes).await {
                        break;
                    }
                },
                Some(Out::Close(code)) => {
                    end.close(code).await;
                    break;
                },
                None => break,
            },
        }
    }
    host.gone.store(true, Ordering::Release);
}

/// The in-memory relay in front of the scripted desktop.
#[derive(Debug, Clone)]
pub struct ScriptedRelay(pub Arc<ScriptedDesktop>);

impl RelayAccess for ScriptedRelay {
    fn claim(&self, _instance: &str, claim: RelayClaim) -> LinkFuture<'_, RelayClaimed> {
        let refusal = self.0.with(|desk| {
            desk.claims.push(claim.clone());
            desk.claim_refusal
        });
        Box::pin(async move {
            if let Some(fault) = refusal {
                return Err(fault);
            }
            Ok(RelayClaimed {
                device_id: systemprompt_identifiers::DeviceId::try_new("device-1").expect("an id"),
                peer_id: claim.peer_id,
                credential: "sprd1_scripted".to_owned(),
            })
        })
    }

    fn dial(
        &self,
        _instance: &str,
        _credential: &str,
        _peer: PeerId,
    ) -> LinkFuture<'_, PhoneRelaySocket> {
        let desktop = Arc::clone(&self.0);
        Box::pin(async move {
            let previous = desktop.with(|desk| desk.serving.take());
            if let Some(previous) = previous {
                let _ended = previous.await;
            }
            let (socket, end) = PhoneRelaySocket::open(64);
            let (out, outbox) = unbounded_channel();
            let (opened, lines) = unbounded_channel();
            let host = Arc::new(Host {
                router: Mutex::new(DesktopRouter::new(
                    desktop.key.public.peer_id(),
                    RouterLimits::default(),
                )),
                out: out.clone(),
                gone: AtomicBool::new(false),
            });
            tokio::spawn(feed(end, Arc::clone(&host), outbox, opened));
            let serving = tokio::spawn(session(Arc::clone(&desktop), host, lines));
            desktop.with(|desk| {
                desk.wire = Some(out);
                desk.serving = Some(serving);
            });
            Ok(socket)
        })
    }

    fn revoke(
        &self,
        instance: &str,
        device: &systemprompt_identifiers::DeviceId,
        bearer: &str,
    ) -> LinkFuture<'_, ()> {
        let call = (
            instance.to_owned(),
            device.as_str().to_owned(),
            bearer.to_owned(),
        );
        self.0.with(|desk| desk.revoked.push(call));
        Box::pin(async { Ok(()) })
    }
}

fn answer_for(desk: &mut Desk, request: RemoteRequest) -> RemoteAnswer {
    let refused = desk
        .refuse
        .filter(|_| !matches!(request, RemoteRequest::Sync));
    desk.requests.push(request);
    refused.map_or(RemoteAnswer::Done, |reason| RemoteAnswer::Refused {
        reason,
    })
}

fn write_events(peer: &mut Peer, stream: u32) {
    for event in snapshot() {
        let line = format!("{event}\n");
        peer.mux_mut()
            .write(stream, line.as_bytes())
            .expect("written");
    }
}

fn handle(
    desktop: &ScriptedDesktop,
    peer: &mut Peer,
    event: MuxEvent,
    bodies: &mut HashMap<u32, Vec<u8>>,
    events: &mut Option<u32>,
) {
    match event {
        MuxEvent::Opened {
            stream,
            request: OpenRequest::Http { method, path, .. },
        } if method == "GET" && path == EVENTS_PATH => {
            peer.mux_mut()
                .respond(stream, 200, StreamHeaders::new())
                .expect("accepted");
            *events = Some(stream);
        },
        MuxEvent::Opened { stream, .. } => {
            bodies.insert(stream, Vec::new());
        },
        MuxEvent::Data { stream, chunk } => {
            peer.mux_mut().consumed(stream, chunk.cost);
            if let Some(body) = bodies.get_mut(&stream) {
                body.extend_from_slice(&chunk.payload);
            }
        },
        MuxEvent::Finished { stream } => {
            let Some(body) = bodies.remove(&stream) else {
                return;
            };
            let request: RemoteRequest = serde_json::from_slice(&body).expect("a request");
            let sync = matches!(request, RemoteRequest::Sync);
            let answer = desktop.with(|desk| answer_for(desk, request));
            if sync && let Some(events) = *events {
                write_events(peer, events);
            }
            let mux = peer.mux_mut();
            mux.respond(stream, 200, StreamHeaders::new())
                .expect("head");
            mux.write(stream, &serde_json::to_vec(&answer).expect("json"))
                .expect("body");
            mux.finish(stream).expect("finished");
        },
        _ => {},
    }
}

async fn accept_on(desktop: &Arc<ScriptedDesktop>, host: &Host, line: LineId) -> Option<Accepted> {
    let mut wire = DesktopWire::new(host, line);
    let first = wire.receive().await.ok()?;
    let policy = Policy(Arc::clone(desktop));
    accept(
        &mut wire,
        &first,
        &desktop.key,
        &policy,
        SessionOptions::default(),
    )
    .await
    .ok()
}

pub fn snapshot() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({"type": "desktop_named", "name": "Studio Mac"}),
        serde_json::json!({"type": "session_updated", "session": {
            "id": SESSION, "project_id": "prj_001a1986eff6b025afcefe594f", "parent_id": null,
            "directory": "/work/hello", "title": "Hello", "agent": null, "model": null,
            "permission": null, "revert": null,
            "summary": {"additions": 0, "deletions": 0, "files": 0}, "metadata": {},
            "created_at": 1_793_558_773_000_i64, "updated_at": 1_793_558_773_000_i64,
            "archived_at": null}}),
    ]
}

async fn attached(
    desktop: &Arc<ScriptedDesktop>,
    host: &Host,
    line: LineId,
    accepted: Accepted,
) -> Option<(Peer, u64, Option<u32>)> {
    match accepted {
        Accepted::Paired { session, phone } => {
            desktop.with(|desk| {
                desk.phone = Some(phone);
                desk.sessions.push(session.id().clone());
            });
            let mut peer = Peer::new(session, false);
            peer.mux_mut().serve(true);
            let generation = peer.generation();
            Some((peer, generation, None))
        },
        Accepted::Reconnected(established) => {
            let resumed = established.resumed;
            let parked = desktop.with(|desk| {
                desk.resumes.push(resumed);
                desk.parked.take()
            });
            let (mut peer, events) = match parked {
                Some((peer, _, events)) if resumed => (peer, events),
                _ => {
                    let mut fresh =
                        Peer::new(established.new_session(SessionOptions::default()), false);
                    fresh.mux_mut().serve(true);
                    (fresh, None)
                },
            };
            let (generation, sealed) = peer.attach(established, now_ms()).ok()?;
            desktop.with(|desk| desk.sessions.push(peer.session().id().clone()));
            host.send_sealed(line, sealed).await;
            Some((peer, generation, events))
        },
    }
}

async fn session(
    desktop: Arc<ScriptedDesktop>,
    host: Arc<Host>,
    mut lines: UnboundedReceiver<LineId>,
) {
    let Some(line) = lines.recv().await else {
        return;
    };
    let Some(accepted) = accept_on(&desktop, &host, line).await else {
        return;
    };
    let Some((mut peer, generation, mut events)) = attached(&desktop, &host, line, accepted).await
    else {
        return;
    };
    host.router.lock().expect("router").authenticated(line);
    let mut bodies = HashMap::new();
    while let Some(ciphertext) = host.next(line).await {
        let Ok(sealed) = peer.deliver(&ciphertext, now_ms()) else {
            break;
        };
        host.send_sealed(line, sealed).await;
        while let Some(event) = peer.mux_mut().poll_event() {
            handle(&desktop, &mut peer, event, &mut bodies, &mut events);
        }
        let sealed = peer.flush(now_ms()).unwrap_or_default();
        host.send_sealed(line, sealed).await;
        if let Some(reason) = peer.closed() {
            let reason = reason.to_string();
            desktop.with(|desk| desk.closed = Some(reason));
            return;
        }
    }
    peer.detach(generation);
    desktop.with(|desk| desk.parked = Some((peer, generation, events)));
}
