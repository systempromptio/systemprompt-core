//! Both ends over an in-memory relay: the phone driver, the desktop router and
//! its wire.

use std::sync::{Arc, Mutex};

use systemprompt_remote::desktop::{
    DesktopLines, DesktopRouter, DesktopWire, LineId, LineTake, Routed, RouterLimits,
};
use systemprompt_remote::error::{RemoteError, RemoteResult};
use systemprompt_remote::keys::{KeyPair, PublicKey};
use systemprompt_remote::mux::{MuxEvent, StreamHeaders};
use systemprompt_remote::pairing::{Pairing, PairingRequest, PairingToken, ShownPairing};
use systemprompt_remote::peer::Peer;
use systemprompt_remote::phone::{PhoneReconnect, pair_phone, reconnect_phone};
use systemprompt_remote::session::{
    AcceptPolicy, Accepted, PairInput, SessionOptions, Wire, accept,
};
use systemprompt_remote::socket::RelayLink;
use systemprompt_remote::{RemoteProtocol, RemoteSessionId};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::support::{NOW, fixture_protocol, key};

struct Link {
    tx: UnboundedSender<Vec<u8>>,
    rx: UnboundedReceiver<Vec<u8>>,
}

impl RelayLink for Link {
    async fn send(&mut self, bytes: Vec<u8>) -> RemoteResult<()> {
        self.tx
            .send(bytes)
            .map_err(|_| RemoteError::closed("relay:1006"))
    }

    async fn receive(&mut self) -> RemoteResult<Vec<u8>> {
        self.rx
            .recv()
            .await
            .ok_or_else(|| RemoteError::closed("relay:1006"))
    }
}

struct Host {
    router: Mutex<DesktopRouter>,
    out: UnboundedSender<Vec<u8>>,
}

impl DesktopLines for Host {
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
        self.out
            .send(bytes)
            .map_err(|_| RemoteError::closed("relay:1006"))
    }
}

struct Policy {
    shown: Option<ShownPairing>,
    devices: Mutex<Vec<PublicKey>>,
    live: Mutex<Option<(RemoteSessionId, u32)>>,
}

impl AcceptPolicy for Policy {
    fn protocol(&self) -> &RemoteProtocol {
        fixture_protocol()
    }
    fn pairing(&self) -> Option<ShownPairing> {
        self.shown.clone()
    }
    fn used(&self, _token: &PairingToken) -> bool {
        false
    }
    fn claim(&self, _token: &PairingToken) -> bool {
        true
    }
    fn device(&self, phone: &PublicKey) -> bool {
        self.devices.lock().unwrap().contains(phone)
    }
    fn session(&self, id: &RemoteSessionId, _phone: &PublicKey) -> Option<u32> {
        self.live
            .lock()
            .unwrap()
            .as_ref()
            .filter(|(live, _)| live == id)
            .map(|(_, received)| *received)
    }
    fn now(&self) -> u64 {
        NOW
    }
}

fn feed(host: Arc<Host>, mut inbox: UnboundedReceiver<Vec<u8>>) -> UnboundedReceiver<LineId> {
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

async fn next_message(host: &Host, line: LineId) -> Vec<u8> {
    loop {
        match host.take(line) {
            LineTake::Message(ciphertext) => return ciphertext,
            LineTake::Empty => host.changed(line).await,
            LineTake::Failed(error) => panic!("{error}"),
        }
    }
}

async fn answer(
    host: Arc<Host>,
    line: LineId,
    desktop: KeyPair,
    policy: Arc<Policy>,
) -> RemoteResult<Accepted> {
    let mut wire = DesktopWire::new(&*host, line);
    let first = wire.receive().await?;
    accept(
        &mut wire,
        &first,
        &desktop,
        &*policy,
        SessionOptions::default(),
    )
    .await
}

#[tokio::test]
async fn a_phone_pairs_requests_drops_and_resumes_through_the_relay() {
    let (desktop_key, phone_key) = (key(), key());
    let pairing = Pairing::create(PairingRequest {
        instance: "https://ai.example.test".to_owned(),
        desktop_key: desktop_key.public,
        now: NOW,
        ttl_ms: 60_000,
        relay: None,
    })
    .unwrap();
    let (to_desktop, desktop_inbox) = unbounded_channel();
    let (to_phone, phone_inbox) = unbounded_channel();
    let mut link = Link {
        tx: to_desktop,
        rx: phone_inbox,
    };
    let host = Arc::new(Host {
        router: Mutex::new(DesktopRouter::new(
            desktop_key.public.peer_id(),
            RouterLimits::default(),
        )),
        out: to_phone,
    });
    let policy = Arc::new(Policy {
        shown: Some(pairing.shown()),
        devices: Mutex::new(Vec::new()),
        live: Mutex::new(None),
    });
    let mut opened = feed(Arc::clone(&host), desktop_inbox);

    let desktop_side = {
        let (host, policy, desktop_key) =
            (Arc::clone(&host), Arc::clone(&policy), desktop_key.clone());
        tokio::spawn(async move {
            let line = opened.recv().await.unwrap();
            (answer(host, line, desktop_key, policy).await, line, opened)
        })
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
    let (accepted, line, mut opened) = desktop_side.await.unwrap();
    let Accepted::Paired {
        session,
        phone: paired_key,
    } = accepted.unwrap()
    else {
        panic!("not paired")
    };
    assert_eq!(paired_key, phone_key.public);
    host.router.lock().unwrap().authenticated(line);
    let mut desktop = Peer::new(session, false);
    desktop.mux_mut().serve(true);

    let stream = phone
        .mux_mut()
        .fetch("GET", "/v1/chats", StreamHeaders::new(), false)
        .unwrap();
    for bytes in channel.seal_all(phone.flush(NOW).unwrap()) {
        link.send(bytes).await.unwrap();
    }
    let ciphertext = next_message(&host, line).await;
    desktop.deliver(&ciphertext, NOW).unwrap();
    assert!(matches!(
        desktop.mux_mut().poll_event(),
        Some(MuxEvent::Opened { .. })
    ));
    desktop
        .mux_mut()
        .respond(stream, 200, StreamHeaders::new())
        .unwrap();
    desktop.mux_mut().write(stream, b"[]").unwrap();
    desktop.mux_mut().finish(stream).unwrap();
    for sealed in desktop.flush(NOW).unwrap() {
        host.send(host.seal(line, sealed).unwrap()).await.unwrap();
    }
    for _ in 0..3 {
        let bytes = link.receive().await.unwrap();
        channel.deliver(&mut phone, &bytes, NOW).unwrap();
    }
    let seen: Vec<MuxEvent> = std::iter::from_fn(|| phone.mux_mut().poll_event()).collect();
    assert!(matches!(&seen[0], MuxEvent::Head { head, .. } if head.status == 200));

    assert!(phone.detach(channel.generation));
    assert!(desktop.detach(desktop.generation()));
    policy.devices.lock().unwrap().push(phone_key.public);
    *policy.live.lock().unwrap() =
        Some((desktop.session().id().clone(), desktop.session().received()));
    let desktop_side = {
        let (host, policy, desktop_key) =
            (Arc::clone(&host), Arc::clone(&policy), desktop_key.clone());
        tokio::spawn(async move {
            let line = opened.recv().await.unwrap();
            (answer(host, line, desktop_key, policy).await, line)
        })
    };
    let mut resumed = Some(phone);
    let request = PhoneReconnect {
        protocol: fixture_protocol(),
        static_key: &phone_key,
        desktop_key: desktop_key.public,
        versions: None,
        options: SessionOptions::default(),
        now: NOW,
    };
    let channel = reconnect_phone(&mut link, request, &mut resumed)
        .await
        .unwrap();
    assert_eq!(channel.generation, 2);
    let (accepted, new_line) = desktop_side.await.unwrap();
    let Accepted::Reconnected(established) = accepted.unwrap() else {
        panic!("not a reconnect")
    };
    assert!(established.resumed);
    let switched = host.router.lock().unwrap().authenticated(new_line);
    assert_eq!(switched.replaced, Some(line));
    let (generation, resend) = desktop.attach(established, NOW).unwrap();
    assert_eq!(generation, 2);
    assert!(resend.is_empty());
    assert_eq!(resumed.unwrap().session().id(), desktop.session().id());
}
