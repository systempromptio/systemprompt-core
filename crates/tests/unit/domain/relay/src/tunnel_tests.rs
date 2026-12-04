//! End to end through the hub: a phone pairs with a desktop over in-memory
//! sockets, sends a prompt that reaches the desktop decrypted, and reads the
//! reply.

use std::sync::{Arc, LazyLock, Mutex};
use std::time::Instant;

use bytes::Bytes;
use systemprompt_identifiers::UserId;
use systemprompt_relay::RelayHub;
use systemprompt_relay::config::RingLimits;
use systemprompt_relay::envelope::{MAX_ENVELOPE, recipient, stamp_sender};
use systemprompt_relay::hub::{RelayEndpoint, Routed as HubRouted};
use systemprompt_relay::ids::{PeerKind, RelayDeviceId};
use systemprompt_remote::desktop::{
    DesktopLines, DesktopRouter, DesktopWire, LineId, LineTake, Routed, RouterLimits,
};
use systemprompt_remote::error::{RemoteError, RemoteResult};
use systemprompt_remote::keys::{KeyPair, PublicKey};
use systemprompt_remote::mux::{MuxEvent, StreamHeaders};
use systemprompt_remote::pairing::{Pairing, PairingRequest, PairingToken, ShownPairing};
use systemprompt_remote::peer::Peer;
use systemprompt_remote::phone::pair_phone;
use systemprompt_remote::session::{
    AcceptPolicy, Accepted, PairInput, SessionOptions, Wire, accept,
};
use systemprompt_remote::socket::RelayLink;
use systemprompt_remote::{RemoteProtocol, RemoteSessionId};
use tokio::sync::mpsc::{Receiver, UnboundedReceiver, unbounded_channel};

const NOW: u64 = 1_800_000_000_000;
const PROMPT: &[u8] =
    br#"{"op":"prompt","session_id":"ses_0123456789abcdef","text":"Summarise the release notes"}"#;
const REPLY: &[u8] = br#"{"outcome":"done"}"#;

fn endpoint(user: &UserId, key: &KeyPair, kind: PeerKind) -> RelayEndpoint {
    RelayEndpoint {
        user: user.clone(),
        peer: key.public.peer_id(),
        device: RelayDeviceId::generate(),
        kind,
    }
}

// Why: what the WebSocket loop does with one inbound binary message: read the
// recipient, stamp the authenticated sender, route.
fn forward(hub: &RelayHub, from: &RelayEndpoint, bytes: Vec<u8>) -> RemoteResult<()> {
    let to = recipient(&bytes, MAX_ENVELOPE).map_err(|_| RemoteError::closed("relay:1008"))?;
    let mut owned = bytes;
    stamp_sender(&mut owned, from.peer);
    match hub.route(from, to, Bytes::from(owned), Instant::now()) {
        HubRouted::Delivered | HubRouted::Held => Ok(()),
        HubRouted::Dropped(_) => Err(RemoteError::closed("relay:dropped")),
    }
}

struct PhoneSocket {
    hub: Arc<RelayHub>,
    me: RelayEndpoint,
    rx: Receiver<Bytes>,
}

impl RelayLink for PhoneSocket {
    async fn send(&mut self, bytes: Vec<u8>) -> RemoteResult<()> {
        forward(&self.hub, &self.me, bytes)
    }

    async fn receive(&mut self) -> RemoteResult<Vec<u8>> {
        self.rx
            .recv()
            .await
            .map(|bytes| bytes.to_vec())
            .ok_or_else(|| RemoteError::closed("relay:1006"))
    }
}

struct DesktopHost {
    hub: Arc<RelayHub>,
    me: RelayEndpoint,
    router: Mutex<DesktopRouter>,
}

impl DesktopLines for DesktopHost {
    fn take(&self, line: LineId) -> LineTake {
        self.router.lock().unwrap().take(line).take
    }
    fn reject(&self, line: LineId) {
        self.router.lock().unwrap().reject(line);
    }
    fn seal(&self, line: LineId, ciphertext: Vec<u8>) -> Option<Vec<u8>> {
        self.router.lock().unwrap().seal(line, ciphertext)
    }
    async fn changed(&self, _line: LineId) {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    async fn send(&self, bytes: Vec<u8>) -> RemoteResult<()> {
        forward(&self.hub, &self.me, bytes)
    }
}

fn fixture_protocol() -> &'static RemoteProtocol {
    static PROTOCOL: LazyLock<RemoteProtocol> =
        LazyLock::new(|| RemoteProtocol::new(b"fixture-relay".to_vec(), "fixture://pair#"));
    &PROTOCOL
}

struct FirstPairing {
    shown: ShownPairing,
}

impl AcceptPolicy for FirstPairing {
    fn protocol(&self) -> &RemoteProtocol {
        fixture_protocol()
    }
    fn pairing(&self) -> Option<ShownPairing> {
        Some(self.shown.clone())
    }
    fn used(&self, _token: &PairingToken) -> bool {
        false
    }
    fn claim(&self, _token: &PairingToken) -> bool {
        true
    }
    fn device(&self, _phone: &PublicKey) -> bool {
        false
    }
    fn session(&self, _id: &RemoteSessionId, _phone: &PublicKey) -> Option<u32> {
        None
    }
    fn now(&self) -> u64 {
        NOW
    }
}

fn feed(host: Arc<DesktopHost>, mut inbox: Receiver<Bytes>) -> UnboundedReceiver<LineId> {
    let (opened, lines) = unbounded_channel();
    tokio::spawn(async move {
        while let Some(bytes) = inbox.recv().await {
            let routed = host.router.lock().unwrap().route(&bytes);
            if let Routed::Opened { line, .. } = routed {
                opened.send(line).unwrap();
            }
        }
    });
    lines
}

async fn next_message(host: &DesktopHost, line: LineId) -> Vec<u8> {
    loop {
        match host.take(line) {
            LineTake::Message(ciphertext) => return ciphertext,
            LineTake::Empty => host.changed(line).await,
            LineTake::Failed(error) => panic!("{error}"),
        }
    }
}

async fn desktop_accepts(
    host: Arc<DesktopHost>,
    mut opened: UnboundedReceiver<LineId>,
    desktop: KeyPair,
    policy: FirstPairing,
) -> (Accepted, LineId) {
    let line = opened.recv().await.unwrap();
    let mut wire = DesktopWire::new(&*host, line);
    let first = wire.receive().await.unwrap();
    let accepted = accept(
        &mut wire,
        &first,
        &desktop,
        &policy,
        SessionOptions::default(),
    )
    .await
    .unwrap();
    (accepted, line)
}

// Why: the desktop reads frames until the request body is whole, then answers.
async fn desktop_serves_one(host: &DesktopHost, line: LineId, desktop: &mut Peer) -> Vec<u8> {
    let mut body = Vec::new();
    let mut stream = None;
    loop {
        let ciphertext = next_message(host, line).await;
        for sealed in desktop.deliver(&ciphertext, NOW).unwrap() {
            host.send(host.seal(line, sealed).unwrap()).await.unwrap();
        }
        while let Some(event) = desktop.mux_mut().poll_event() {
            match event {
                MuxEvent::Opened { stream: id, .. } => stream = Some(id),
                MuxEvent::Data { chunk, .. } => body.extend_from_slice(&chunk.payload),
                MuxEvent::Finished { stream: id } => {
                    let mux = desktop.mux_mut();
                    mux.respond(id, 200, StreamHeaders::new()).unwrap();
                    mux.write(id, REPLY).unwrap();
                    mux.finish(id).unwrap();
                    for sealed in desktop.flush(NOW).unwrap() {
                        host.send(host.seal(line, sealed).unwrap()).await.unwrap();
                    }
                    assert_eq!(stream, Some(id));
                    return body;
                },
                _ => {},
            }
        }
    }
}

#[tokio::test]
async fn a_prompt_from_the_phone_reaches_the_desktop_through_the_hub_and_a_reply_returns() {
    let (desktop_key, phone_key) = (KeyPair::generate().unwrap(), KeyPair::generate().unwrap());
    let user = UserId::new("person-1");
    let hub = Arc::new(RelayHub::new(RingLimits::default(), 64));
    let desktop_end = endpoint(&user, &desktop_key, PeerKind::Desktop);
    let phone_end = endpoint(&user, &phone_key, PeerKind::Phone);
    let at_desktop = hub.attach(&desktop_end, Instant::now()).unwrap();
    let at_phone = hub.attach(&phone_end, Instant::now()).unwrap();

    let pairing = Pairing::create(PairingRequest {
        instance: "https://demo.example".to_owned(),
        desktop_key: desktop_key.public,
        now: NOW,
        ttl_ms: 60_000,
        relay: None,
    })
    .unwrap();
    let host = Arc::new(DesktopHost {
        hub: Arc::clone(&hub),
        me: desktop_end,
        router: Mutex::new(DesktopRouter::new(
            desktop_key.public.peer_id(),
            RouterLimits::default(),
        )),
    });
    let opened = feed(Arc::clone(&host), at_desktop.rx);
    let desktop_side = tokio::spawn(desktop_accepts(
        Arc::clone(&host),
        opened,
        desktop_key.clone(),
        FirstPairing {
            shown: pairing.shown(),
        },
    ));

    let mut link = PhoneSocket {
        hub: Arc::clone(&hub),
        me: phone_end,
        rx: at_phone.rx,
    };
    let input = PairInput {
        protocol: fixture_protocol(),
        static_key: &phone_key,
        pairing: &pairing,
        now: NOW,
        options: SessionOptions::default(),
        versions: None,
    };
    let (mut phone, mut channel) = pair_phone(&mut link, input).await.unwrap();
    let (accepted, line) = desktop_side.await.unwrap();
    let Accepted::Paired {
        session,
        phone: paired,
    } = accepted
    else {
        panic!("not paired")
    };
    assert_eq!(paired, phone_key.public);
    host.router.lock().unwrap().authenticated(line);
    let mut desktop = Peer::new(session, false);
    desktop.mux_mut().serve(true);

    let stream = phone
        .mux_mut()
        .fetch("POST", "/v1/remote", StreamHeaders::new(), true)
        .unwrap();
    phone.mux_mut().write(stream, PROMPT).unwrap();
    phone.mux_mut().finish(stream).unwrap();
    for bytes in channel.seal_all(phone.flush(NOW).unwrap()) {
        link.send(bytes).await.unwrap();
    }

    let heard = desktop_serves_one(&host, line, &mut desktop).await;
    assert_eq!(heard, PROMPT);

    let mut reply = Vec::new();
    let mut status = None;
    while status.is_none() || !reply.ends_with(b"}") {
        let bytes = link.receive().await.unwrap();
        for back in channel.deliver(&mut phone, &bytes, NOW).unwrap() {
            link.send(back).await.unwrap();
        }
        while let Some(event) = phone.mux_mut().poll_event() {
            match event {
                MuxEvent::Head { head, .. } => status = Some(head.status),
                MuxEvent::Data { chunk, .. } => reply.extend_from_slice(&chunk.payload),
                _ => {},
            }
        }
    }
    assert_eq!(status, Some(200));
    assert_eq!(reply, REPLY);
}
